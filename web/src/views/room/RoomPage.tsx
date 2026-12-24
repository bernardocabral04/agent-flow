// The room at `/e/<environment>/<effort>/rooms/<room>` (VW-1; ADR 0003, 0007,
// 0028; spec "The room"; User Stories 14 to 19, 21 and 22). Ported from
// matt-board's `web/src/views/room/RoomPage.tsx` and `Dots.tsx`.
//
// One Card at a time (`Card.tsx`): the progress dots and, on the Mac, J/K
// (J back, K on, as the keys sit left to right, and the ‹ J / K › buttons)
// move between them; 1..N pick the shown Card's options, N+1 goes to its
// own-words box, and A accepts a Resolution card. The page opens on the first
// Card not yet answered (a read-only room on its Resolution card), and a new
// Round arriving while Bernardo is in the room moves him to its first Card.
// His own-words drafts live here, per Card, so moving between Cards (or a
// refused staging) never loses them.
//
// Staging and Send go through `useStaged`; the bottom dock (`Dock.tsx`) shows
// the staged chips, Wrap up and the Send button. An item staged on a Card
// that has since changed shows on that Card with Keep and Drop (one whose
// Card is gone or unreadable, above the Card, Drop only); the Send button's
// "Resolve k changed items ›" goes to the first.
//
// The room's context (ticket 76): the header (`RoomHeader`); the Card's
// thread (`ThreadPanel`), opened by "Thread (n)" under the Card, as a side
// panel that pushes the room aside on the Mac and inline under the Card on
// the phone; a prototype room's Prototype (`PrototypePane`) filling the
// right half on the Mac, a row above the dots on the phone, with full screen
// and its feedback (`FeedbackPanel`), a side panel like a thread's or over
// the full-screen Prototype; and the dock's "you are here" strip
// (`YouAreHere`). One side panel shows at a time. While a dialog is open (the
// full-screen Prototype, the image viewer) the page's keys do nothing.
//
// The data is the room route's model (`useModel`, VW-2): live, or the last
// known state while the Environment is offline (VW-4), when the page says
// "offline since …" and nothing stages or sends. A Card's answer is then
// prepared on this device instead (`usePreparedAnswers`, the browser store's
// `room-answer` rows; ADR 0034), shown on its Card, and staged only when
// Bernardo chooses to once the Environment is back: nothing leaves by itself.

import "./room.css";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import type { Connection } from "../../api/client";
import { prepareAnswer } from "../../api/useAction";
import { useModel } from "../../api/useModel";
import type { AnswerChoice } from "../../generated/AnswerChoice";
import type { Card as CardModel } from "../../generated/Card";
import type { CardView } from "../../generated/CardView";
import type { ChangedItem as ChangedFlag } from "../../generated/ChangedItem";
import type { EffortId } from "../../generated/EffortId";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { StagedItems } from "../../generated/StagedItems";
import { LABEL_JOIN } from "../../generated/words";
import { pathOf } from "../../router";
import { type OfflineMark, offlineMark } from "../../shell/homes";
import { ShellLink } from "../../shell/ShellLink";
import { deletePrepared, listPrepared } from "../../store/prepared";
import { Button } from "../../ui/Button";
import { Icon } from "../../ui/Icon";
import { OfflineChip } from "../../ui/OfflineChip";
import { useIsPhone } from "../../ui/useIsPhone";
import { Card, ChangedItem, flagKey, type PreparedAnswer } from "./Card";
import { Dock } from "./Dock";
import { FeedbackPanel, feedbackCount } from "./FeedbackPanel";
import { PrototypePane } from "./PrototypePane";
import { RoomHeader } from "./RoomHeader";
import { PanelToggle, type ThreadHook, ThreadPanel, threadCount } from "./ThreadPanel";
import {
  canKeep,
  cardName,
  cardOf,
  cardsOf,
  changedRef,
  chipKeyOf,
  dropChanged,
  restage,
  snapshotOf,
  stagedChips,
  useStaged,
  viewId,
} from "./useStaged";

export function RoomPage({
  environment,
  effort,
  room,
}: {
  environment: EnvironmentId;
  effort: EffortId;
  room: string;
}) {
  // A new room starts afresh: its own Card, its own drafts.
  return (
    <Room
      key={`${environment}/${effort}/${room}`}
      environment={environment}
      effort={effort}
      room={room}
    />
  );
}

/**
 * Where the room opens: a read-only room on its Resolution card (what it
 * settled), if it has one; else the first Card not yet answered, else the first.
 */
function firstCard(cards: readonly CardView[], readOnly: boolean): string | null {
  const resolution = readOnly
    ? cards.findLast((c) => c.kind === "card" && c.card.resolution !== null)
    : undefined;
  const open = cards.find((c) => c.kind === "broken" || c.card.status !== "answered");
  const at = resolution ?? open ?? cards[0];
  return at === undefined ? null : viewId(at);
}

/** Whether a Send the room has not handled carries this Card, as the daemon serves it (ADR 0046). */
function isSent(view: CardView): boolean {
  return view.kind === "card" && view.send?.kind === "sent";
}

/** A key press meant for a field, not for the page's shortcuts. */
function typing(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
}

/**
 * Number key `n` on the shown Card: 1..N press its option buttons (an
 * answered or read-only Card shows its options without buttons, so nothing
 * happens); N+1 focuses its own-words box. True when the key did something.
 */
function pickByNumber(box: HTMLElement | null, n: number): boolean {
  const card = box?.querySelector("[data-card]");
  if (card === null || card === undefined) return false;
  const options = card.querySelectorAll("[data-card-option]");
  if (n <= options.length) {
    const option = options[n - 1];
    if (!(option instanceof HTMLButtonElement) || option.disabled) return false;
    option.click();
    return true;
  }
  const words = card.querySelector<HTMLTextAreaElement>("[data-card-own-text]");
  if (n !== options.length + 1 || words === null || words.disabled) return false;
  words.focus();
  return true;
}

/** A on the shown Card: presses its Accept resolution button, which only an open Resolution card has. */
function acceptResolution(box: HTMLElement | null): boolean {
  const button = box?.querySelector('[data-card] [data-card-accept="resolution"]');
  if (!(button instanceof HTMLButtonElement) || button.disabled) return false;
  button.click();
  return true;
}

/** A room Card's prepared answer's key in the browser store (its row's `ask`): `<room>/<card id>`. */
function preparedKey(room: string, card: string): string {
  return `${room}/${card}`;
}

/** A `room-answer` row's body. */
interface PreparedBody {
  readonly choice: AnswerChoice;
  readonly snapshot: PreparedAnswer["snapshot"];
}

/**
 * The answers prepared on this device for `room`'s Cards, by Card id, with
 * prepare and drop. Prepared only while the Environment is offline
 * (`prepareAnswer` keeps nothing otherwise).
 */
function usePreparedAnswers(environment: EnvironmentId, effort: EffortId, room: string) {
  const [rows, setRows] = useState<ReadonlyMap<string, PreparedAnswer>>(new Map());
  const reload = useCallback((): void => {
    const prefix = preparedKey(room, "");
    void listPrepared(environment)
      .then((all) => {
        const mine = new Map<string, PreparedAnswer>();
        for (const row of all) {
          if (row.route !== "room-answer" || row.effort !== effort || !row.ask.startsWith(prefix)) {
            continue;
          }
          const body = row.body as PreparedBody;
          mine.set(row.ask.slice(prefix.length), {
            choice: body.choice,
            snapshot: body.snapshot,
            at: row.preparedAt,
          });
        }
        return mine;
      })
      .then(setRows)
      .catch(() => setRows(new Map()));
  }, [environment, effort, room]);
  useEffect(reload, [reload]);
  /** Keeps `choice` for `card`; answers whether it was kept (only while the Environment is offline). */
  const prepare = useCallback(
    async (card: CardModel, choice: AnswerChoice): Promise<boolean> => {
      const body: PreparedBody = { choice, snapshot: snapshotOf(card) };
      const kept = await prepareAnswer(environment, "room-answer", {
        effort,
        ask: preparedKey(room, card.id),
        body,
      }).catch(() => false);
      reload();
      return kept;
    },
    [environment, effort, room, reload],
  );
  const drop = useCallback(
    (card: string): void => {
      void deletePrepared(environment, effort, preparedKey(room, card)).then(reload);
    },
    [environment, effort, room, reload],
  );
  return { rows, prepare, drop };
}

/** The Environment's Offline mark, kept through a retry's `connecting`. */
function useOfflineMark(connection: Connection | null): OfflineMark | null {
  const mark = useRef<OfflineMark | null>(null);
  mark.current = offlineMark(mark.current, connection);
  return mark.current;
}

function Room({
  environment,
  effort,
  room,
}: {
  environment: EnvironmentId;
  effort: EffortId;
  room: string;
}) {
  const model = useModel(environment, { route: "room", effort, room });
  const phone = useIsPhone();
  const offline = useOfflineMark(model.connection);
  const staged = useStaged(environment, effort, room, model);
  const prepared = usePreparedAnswers(environment, effort, room);
  const [chosen, setChosen] = useState<string | null>(null);
  const [drafts, setDrafts] = useState<Readonly<Record<string, string | undefined>>>({});
  // "Resolve k changed items ›" pressed: the changed item to bring into view, once.
  const [attention, setAttention] = useState<string | null>(null);
  // The side panel open (a Card's thread or the Prototype's feedback), and
  // whether it was just opened (the keyboard moves into it once).
  const [panel, setPanel] = useState<ThreadHook | null>(null);
  const [panelFocus, setPanelFocus] = useState(false);
  const [full, setFull] = useState(false);
  // His reply drafts, per Card, and his feedback draft: kept while panels close.
  const [replyDrafts, setReplyDrafts] = useState<Readonly<Record<string, string | undefined>>>({});
  const [feedbackDraft, setFeedbackDraft] = useState("");
  const threadToggle = useRef<HTMLSpanElement>(null);
  const feedbackSide = useRef<HTMLDivElement>(null);
  const focused = useCallback(() => setPanelFocus(false), []);
  const togglePanel = (which: ThreadHook): void => {
    const next = panel === which ? null : which;
    setPanel(next);
    setPanelFocus(next !== null);
  };
  const closePanel = (which: ThreadHook): void => {
    setPanel((open) => (open === which ? null : open));
    // The keyboard goes back to the toggle that opened it: in full screen, the dialog's own.
    const slot =
      which === "thread"
        ? threadToggle.current
        : full
          ? document.querySelector("[data-proto-fullscreen]")
          : feedbackSide.current;
    slot?.querySelector<HTMLButtonElement>(`[data-${which}-toggle]`)?.focus();
  };

  const view = model.data;
  const cards = cardsOf(view);
  const readOnly = view?.readOnly != null;
  const current =
    chosen !== null && cards.some((c) => viewId(c) === chosen)
      ? chosen
      : firstCard(cards, readOnly);
  const index = cards.findIndex((c) => viewId(c) === current);

  // The opening Card is fixed once: a later answer never moves him on by itself.
  useEffect(() => {
    if (chosen === null && current !== null) setChosen(current);
  }, [chosen, current]);
  // The one exception: a new Round arriving while he is in this room moves him
  // to its first Card, once per Round. The Round the page opened on moves nothing.
  const latestRound = cards.reduce(
    (most, c) => (c.kind === "card" && c.card.round > most ? c.card.round : most),
    0,
  );
  const seenRound = useRef<number | null>(null);
  useEffect(() => {
    if (latestRound === 0) return;
    const seen = seenRound.current;
    seenRound.current = Math.max(seen ?? 0, latestRound);
    if (seen === null || latestRound <= seen) return;
    const first = cards.find((c) => c.kind === "card" && c.card.round === latestRound);
    if (first !== undefined) {
      setChosen(viewId(first));
      setAttention(null);
    }
  }, [latestRound, cards]);

  // J/K and the number keys, read through refs so the listener is added once.
  const focusBox = useRef<HTMLDivElement>(null);
  const step = useRef<(by: number) => void>(() => undefined);
  step.current = (by: number): void => {
    const next = cards[Math.min(Math.max(index + by, 0), cards.length - 1)];
    if (next !== undefined) {
      setChosen(viewId(next));
      setAttention(null);
    }
  };
  const go = useCallback((id: string) => {
    setChosen(id);
    setAttention(null);
  }, []);
  const attended = useCallback(() => setAttention(null), []);
  useEffect(() => {
    if (phone) return;
    const onKey = (event: KeyboardEvent): void => {
      if (event.ctrlKey || event.metaKey || event.altKey || event.defaultPrevented) return;
      // A field's keys are his words; the image viewer (a dialog) keeps its own.
      if (typing(event.target)) return;
      if (event.target instanceof Element && event.target.closest("dialog") !== null) return;
      // A dialog over the room (full screen, the image viewer) keeps every key, wherever focus is.
      if (document.querySelector("dialog[open]") !== null) return;
      if (event.key === "j" || event.key === "J") step.current(-1);
      else if (event.key === "k" || event.key === "K") step.current(1);
      else if (/^[1-9]$/.test(event.key) && pickByNumber(focusBox.current, Number(event.key))) {
        event.preventDefault();
      } else if ((event.key === "a" || event.key === "A") && acceptResolution(focusBox.current)) {
        event.preventDefault();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [phone]);

  const shell = (children: ReactNode) => (
    <main
      className="room"
      data-view="room"
      data-environment={environment}
      data-effort={effort}
      data-room={room}
      data-connection={model.connection?.kind ?? "none"}
    >
      {offline === null ? null : (
        <p className="room-offline" role="status" data-room-offline="">
          <OfflineChip since={offline.since} needsRelease={offline.needsRelease} />
          <span>The last state this device saw. Nothing stages or sends until it is back.</span>
        </p>
      )}
      {children}
    </main>
  );

  if (view === undefined) {
    return shell(
      <NoRoom
        environment={environment}
        effort={effort}
        room={room}
        state={
          model.refusal === undefined
            ? offline === null
              ? { kind: "loading" }
              : { kind: "not-seen" }
            : model.refusal.code === "not-found"
              ? { kind: "not-found" }
              : { kind: "refused", line: model.refusal.error }
        }
        retry={model.refresh}
      />,
    );
  }

  if (view.record === null) {
    return shell(
      <>
        <RoomHeader environment={environment} view={view} />
        <p className="room-notice room-notice-error" role="alert" data-room-notice="broken">
          <Icon name="triangle-alert" />
          <span>
            The Board can't read this room's Record
            {view.broken === null ? "." : `${LABEL_JOIN}${view.broken.error}`}
          </span>
        </p>
      </>,
    );
  }

  const shown = cards[index];
  const disabled = staged.disabled || staged.busy;
  // Items staged on Cards that changed: on their Card, or above it when the
  // Card is gone or unreadable. A read-only room shows none.
  const flags = readOnly ? [] : staged.changed;
  const chips = stagedChips(staged.items, cards, staged.changed);
  const changedEl = (c: ChangedFlag) => {
    const target = cardOf(cards, c.card);
    return (
      <ChangedItem
        key={flagKey(c)}
        environment={environment}
        effort={effort}
        item={c}
        label={chips.find((x) => x.key === chipKeyOf(c))?.label ?? `${c.item} on ${c.card}`}
        canKeep={target !== undefined && canKeep(staged.items, c, target)}
        disabled={disabled}
        onKeep={() => {
          if (target !== undefined) {
            staged.edit((items) => restage(items, changedRef(c), target), c.card);
          }
        }}
        onDrop={() => staged.edit((items) => dropChanged(items, c), c.card)}
        attention={attention === flagKey(c)}
        onAttended={attended}
      />
    );
  };
  const orphans = flags.filter((c) => cardOf(cards, c.card) === undefined);
  const onCard = shown === undefined ? [] : flags.filter((c) => c.card === viewId(shown));
  const resolve = (): void => {
    const first = flags[0];
    if (first === undefined) return;
    if (cardOf(cards, first.card) !== undefined) setChosen(first.card);
    setAttention(flagKey(first));
  };

  const prototype = view.record.prototype;
  const readable = shown?.kind === "card" ? shown : null;
  const roomName = view.record.name;
  const threadOpen = panel === "thread" && readable !== null;
  const threadEl = (variant: "panel" | "inline") =>
    readable === null ? null : (
      <ThreadPanel
        key={`thread-${readable.card.id}`}
        environment={environment}
        effort={effort}
        id="room-thread"
        card={readable.card}
        md={readable.md}
        name={cardName(readable.card.id, cards)}
        roomName={roomName}
        staged={staged}
        locked={readOnly || isSent(readable)}
        variant={variant}
        draft={replyDrafts[readable.card.id] ?? ""}
        onDraft={(text) => setReplyDrafts((d) => ({ ...d, [readable.card.id]: text }))}
        onClose={() => closePanel("thread")}
        focus={panelFocus}
        onFocused={focused}
      />
    );
  const feedbackOpen = panel === "feedback" && prototype !== null;
  const feedbackEl = (variant: "panel" | "overlay") =>
    prototype === null ? null : (
      <FeedbackPanel
        environment={environment}
        effort={effort}
        id="room-feedback"
        prototype={prototype}
        roomName={roomName}
        staged={staged}
        locked={readOnly}
        variant={variant}
        draft={feedbackDraft}
        onDraft={setFeedbackDraft}
        onClose={() => closePanel("feedback")}
        focus={panelFocus}
        onFocused={focused}
      />
    );
  const prototypeEl =
    prototype === null ? null : (
      <PrototypePane
        environment={environment}
        effort={effort}
        room={room}
        prototype={prototype}
        phone={phone}
        offline={offline !== null}
        full={full}
        onFull={(open) => {
          setFull(open);
          // On the phone the feedback lives only in full screen.
          if (!open && phone && panel === "feedback") setPanel(null);
        }}
        feedback={{
          count: feedbackCount(prototype, staged),
          open: feedbackOpen,
          controls: "room-feedback",
          onToggle: () => togglePanel("feedback"),
          panel: feedbackEl("overlay"),
        }}
      />
    );
  // The Mac's side panel, beside the room; none while full screen holds the feedback.
  const side = phone
    ? null
    : threadOpen
      ? threadEl("panel")
      : feedbackOpen && !full
        ? feedbackEl("panel")
        : null;
  const bodyClass = [
    "room-body",
    prototype === null || phone ? null : "room-split",
    side === null ? null : "room-with-panel",
  ]
    .filter(Boolean)
    .join(" ");

  return shell(
    <>
      <RoomHeader environment={environment} view={view} />
      <div className={bodyClass} data-room-body="">
        <div className="room-main" ref={focusBox}>
          {phone ? prototypeEl : null}
          {cards.length === 0 || current === null ? (
            <p className="room-notice" role="status" data-room-notice="no-cards">
              The room has not published its first Round yet.
            </p>
          ) : (
            <>
              <div className="room-nav">
                <Dots cards={cards} current={current} items={staged.items} onGo={go} />
                {phone ? null : (
                  <span className="room-nav-keys">
                    <Button
                      size="sm"
                      aria-label="Previous card (J)"
                      disabled={index <= 0}
                      onClick={() => step.current(-1)}
                      data-room-prev=""
                    >
                      <Icon name="chevron-left" />J
                    </Button>
                    <Button
                      size="sm"
                      aria-label="Next card (K)"
                      disabled={index >= cards.length - 1}
                      onClick={() => step.current(1)}
                      data-room-next=""
                    >
                      K
                      <Icon name="chevron-right" />
                    </Button>
                  </span>
                )}
              </div>
              {orphans.length === 0 ? null : (
                <div className="room-orphans" data-room-orphans="">
                  {orphans.map(changedEl)}
                </div>
              )}
              {shown === undefined ? null : (
                <Card
                  key={viewId(shown)}
                  environment={environment}
                  effort={effort}
                  view={shown}
                  cards={cards}
                  staged={staged.items.cards[viewId(shown)]}
                  wrapped={staged.items.wrap?.cards[viewId(shown)] !== undefined}
                  readOnly={readOnly}
                  disabled={disabled}
                  offline={offline !== null}
                  // What `prepareAnswer` keeps: only while the connection says offline
                  // (not while a retry is `connecting`).
                  canPrepare={model.connection?.kind === "offline" && !readOnly && !staged.busy}
                  prepared={prepared.rows.get(viewId(shown)) ?? null}
                  onPrepare={(choice) =>
                    shown.kind === "card"
                      ? prepared.prepare(shown.card, choice)
                      : Promise.resolve(false)
                  }
                  onDropPrepared={() => prepared.drop(viewId(shown))}
                  draft={drafts[viewId(shown)]}
                  onDraft={(text) => setDrafts((d) => ({ ...d, [viewId(shown)]: text }))}
                  onEdit={staged.edit}
                  refusal={staged.error?.card === viewId(shown) ? staged.error.line : null}
                  onGo={go}
                  extra={onCard.length === 0 ? undefined : onCard.map(changedEl)}
                />
              )}
              {readable === null ? null : (
                <span className="room-thread-toggle" ref={threadToggle}>
                  <PanelToggle
                    hook="thread"
                    count={threadCount(readable.card, staged)}
                    fresh={readable.send?.kind === "asked-back" ? readable.send.threadNew : 0}
                    open={threadOpen}
                    controls="room-thread"
                    onToggle={() => togglePanel("thread")}
                  />
                </span>
              )}
              {phone && threadOpen ? threadEl("inline") : null}
            </>
          )}
        </div>
        {prototype === null || phone ? null : (
          <div className="room-side" ref={feedbackSide}>
            {prototypeEl}
          </div>
        )}
        {side === null ? null : <div className="room-panel">{side}</div>}
      </div>
      <Dock
        environment={environment}
        view={view}
        cards={cards}
        staged={staged}
        shown={shown === undefined ? null : viewId(shown)}
        onResolve={resolve}
      />
    </>,
  );
}

/** A dot's look: staged (what goes in the next Send), then sent, answered or deferred. */
type DotLook = "staged" | "sent" | "answered" | "deferred" | "broken";

/** A dot's look: staged first (what goes in the next Send), then sent (ADR 0046), answered, deferred. */
function dotState(view: CardView, items: StagedItems): DotLook | null {
  if (view.kind === "broken") return "broken";
  const id = view.card.id;
  if (items.cards[id] !== undefined || items.wrap?.cards[id] !== undefined) return "staged";
  if (view.send?.kind === "sent") return "sent";
  if (view.card.status === "answered") return "answered";
  return view.card.status === "deferred" ? "deferred" : null;
}

/**
 * The progress dots (ADR 0007, 0046): one per Card, in the Record's order,
 * with a bar where a new Round starts. The current Card's dot is filled, a
 * Card with something staged takes the pending-action lime, a sent one the
 * working blue, underlined with the other Cards of its Send until the room
 * handles it, an answered one the done teal, a deferred one a dashed ring,
 * an open one a hollow ring. Each dot goes to its Card; on the phone they are
 * the room's only navigation.
 */
function Dots({
  cards,
  current,
  items,
  onGo,
}: {
  cards: readonly CardView[];
  current: string;
  items: StagedItems;
  onGo: (id: string) => void;
}) {
  const at = cards.findIndex((c) => viewId(c) === current);
  let lastRound: number | null = null;
  return (
    <nav className="room-dots" aria-label="Cards" data-room-dots="">
      <span className="room-dots-row">
        {cards.map((c) => {
          const id = viewId(c);
          const state = dotState(c, items);
          const round = c.kind === "card" ? c.card.round : null;
          const starts = round !== null && lastRound !== null && round !== lastRound;
          if (round !== null) lastRound = round;
          const name =
            c.kind === "card" && c.card.resolution !== null ? "Resolution card" : `Card ${id}`;
          const send = c.kind === "card" && c.send?.kind === "sent" ? c.send.n : undefined;
          return (
            <span key={id} className="room-dot-slot" data-dot-send={send}>
              {starts ? (
                <span className="room-dots-divider" aria-hidden="true" data-round-start={round} />
              ) : null}
              <button
                type="button"
                className="room-dot"
                aria-label={name}
                aria-current={id === current ? "true" : undefined}
                title={state === null ? name : `${name}${LABEL_JOIN}${state}`}
                onClick={() => onGo(id)}
                data-dot={id}
                data-dot-state={state ?? "open"}
              >
                <span className="room-dot-mark" aria-hidden="true" data-dot-mark="" />
              </button>
            </span>
          );
        })}
      </span>
      <span className="room-dots-where" data-room-where="">
        {at + 1} of {cards.length}
      </span>
    </nav>
  );
}

/** Why there is no room to show. */
type NoRoomState =
  | { kind: "loading" }
  /** Offline, and never seen on this device. */
  | { kind: "not-seen" }
  | { kind: "not-found" }
  | { kind: "refused"; line: string };

/** What the page says with no room to show. */
function NoRoom({
  environment,
  effort,
  room,
  state,
  retry,
}: {
  environment: EnvironmentId;
  effort: EffortId;
  room: string;
  state: NoRoomState;
  retry: () => Promise<void>;
}) {
  const [retrying, setRetrying] = useState(false);
  if (state.kind === "not-found") {
    return (
      <div className="room-notice room-notice-error" role="alert" data-room-notice="not-found">
        <Icon name="triangle-alert" />
        <span>There is no room “{room}” in this effort.</span>
        <ShellLink
          className="btn btn-default btn-sm"
          to={pathOf({ view: "effort", environment, effort })}
          data-room-back=""
        >
          Back to the effort
        </ShellLink>
      </div>
    );
  }
  if (state.kind === "refused") {
    const again = (): void => {
      setRetrying(true);
      void retry().finally(() => setRetrying(false));
    };
    return (
      <div className="room-notice room-notice-error" role="alert" data-room-notice="refused">
        <Icon name="triangle-alert" />
        <span>
          The room did not load{LABEL_JOIN}
          {state.line}
        </span>
        <Button
          size="sm"
          onClick={again}
          disabled={retrying}
          aria-busy={retrying}
          data-room-retry=""
        >
          <Icon name="refresh-cw" />
          Try again
        </Button>
      </div>
    );
  }
  if (state.kind === "not-seen") {
    return (
      <p className="room-notice" role="status" data-room-notice="not-seen">
        This device has not seen this room yet. It shows once its Environment is back.
      </p>
    );
  }
  return (
    <p className="room-notice" role="status" data-room-notice="loading">
      Loading…
    </p>
  );
}
