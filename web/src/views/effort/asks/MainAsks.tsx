// "Main asks you" (ADR 0028, 0030, 0036; spec "The effort page", User Stories
// 24 to 41): main's asks at the top of the effort page, under the Banners and
// above the Status band, with the count of those that wait on Bernardo.
//
// The effort model lists the asks open first, oldest first, then the answered
// ones. The oldest that waits on Bernardo is expanded, the rest fold to a
// line, and the answered ones sit under them behind one link-style button,
// "Show past asks (n)" (the choice is this view's, kept nowhere); a folded line
// opens on a click. An ask is addressable as `#ask-<n>` (home's cards, the
// Status band): arriving there, or moving there within the page, expands that
// ask in the oldest's place, shows the past asks when it is one of them, and
// brings it into view. An ask waits on him while it is
// open, unless it is a Secret Card whose value is already stored or taken, or
// it was left open when the effort finished. Each expanded ask is its own
// Card with its own Send (AskCard, SecretCard). An answer sent from here that
// the ask log took but T3 did not (the daemon's 503, "send it again") keeps
// its Card where it was, with the refusal and its Send, until a send of it
// reaches main. An answered one says what was answered and how: on the Board
// (sent, or recorded by main) or "via conversation".
//
// The data is the effort route's model (`useModel`), live, or the last known
// state while the Environment is offline (VW-4), when every send is disabled
// and an answer can be prepared on this device instead (BST-4).

import "./asks.css";
import {
  type ReactNode,
  useCallback,
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { useModel } from "../../../api/useModel";
import type { AskKind } from "../../../generated/AskKind";
import type { AskVia } from "../../../generated/AskVia";
import type { AskView } from "../../../generated/AskView";
import type { EffortId } from "../../../generated/EffortId";
import type { EnvironmentId } from "../../../generated/EnvironmentId";
import { JOIN, LEFT_OPEN } from "../../../generated/words";
import { MdView } from "../../../markdown/MdView";
import { subscribeLocation } from "../../../router";
import { type OfflineMark, offlineMark } from "../../../shell/homes";
import { deletePrepared, listPrepared, type PreparedRow } from "../../../store/prepared";
import { AskKindChip } from "../../../ui/AskKindChip";
import { Count } from "../../../ui/Count";
import { Icon, type IconName } from "../../../ui/Icon";
import { OfflineChip } from "../../../ui/OfflineChip";
import { ageText, timeText } from "../../../ui/time";
import { ViaConversationChip } from "../../../ui/ViaConversationChip";
import { AskCard } from "./AskCard";
import { SecretCard } from "./SecretCard";

/** Each kind's icon on its line. */
const KIND_ICONS: Readonly<Record<AskKind, IconName>> = {
  fyi: "info",
  "hard-stop": "hand",
  consent: "hand",
  secret: "key-round",
  pr: "git-pull-request",
};

/** Whether an ask waits on Bernardo. */
export function waitsOnYou(ask: AskView): boolean {
  if (ask.status.kind !== "open" || ask.leftOpen || ask.card === null) return false;
  return ask.kind !== "secret" || ask.secret === null || ask.secret.kind === "empty";
}

/** The ask a location's `#ask-<n>` names; `null` for any other `#`. */
function askOfHash(hash: string): number | null {
  const named = /^#ask-(\d+)$/.exec(hash);
  return named === null ? null : Number(named[1]);
}

/** The answers prepared on this device for one effort, by ask, and a way to read them again. */
function usePrepared(environment: EnvironmentId, effort: EffortId) {
  const [rows, setRows] = useState<ReadonlyMap<string, PreparedRow>>(new Map());
  const reload = useCallback((): void => {
    void listPrepared(environment)
      .then((all) => new Map(all.filter((r) => r.effort === effort).map((r) => [r.ask, r])))
      .then(setRows)
      .catch(() => setRows(new Map()));
  }, [environment, effort]);
  useEffect(reload, [reload]);
  return { rows, reload };
}

export function MainAsks({
  environment,
  effort,
}: {
  environment: EnvironmentId;
  effort: EffortId;
}) {
  const model = useModel(environment, { route: "effort", effort });
  const prepared = usePrepared(environment, effort);
  const [toggled, setToggled] = useState<ReadonlyMap<number, boolean>>(new Map());
  // Asks whose answer went from here and has not been seen to reach main.
  const [sending, setSending] = useState<ReadonlySet<number>>(new Set());
  const asks = model.data?.asks ?? [];
  // Logged but not taken by T3, it still waits: its Card keeps the refusal and its Send.
  const waits = (ask: AskView): boolean =>
    waitsOnYou(ask) || (sending.has(ask.ask) && ask.status.kind === "sent");
  const waiting = asks.filter(waits);
  const answered = asks.filter((a) => !waits(a));
  // The answered ones are behind a button until it is pressed.
  const [pastShown, setPastShown] = useState(false);
  // An ask just answered here: once it no longer waits (and so has moved
  // under the fold), focus goes to the button that shows the past asks, or to
  // its line when they are shown, its Send being gone.
  const [answeredHere, setAnsweredHere] = useState<number | null>(null);
  const list = useRef<HTMLElement>(null);
  useEffect(() => {
    if (answeredHere === null) return;
    const now = asks.find((a) => a.ask === answeredHere);
    if (now !== undefined && waitsOnYou(now)) return;
    setAnsweredHere(null);
    list.current
      ?.querySelector<HTMLButtonElement>(
        pastShown ? `[data-ask="${answeredHere}"] [data-ask-toggle]` : "[data-ask-past-toggle]",
      )
      ?.focus();
  }, [answeredHere, asks, pastShown]);
  const connection = model.connection;
  // Kept through a retry's `connecting`, as the page's own mark is.
  const mark = useRef<OfflineMark | null>(null);
  mark.current = offlineMark(mark.current, connection);
  const offline = mark.current;
  // The ask the location's `#` names: it opens, whatever was folded, and comes into view.
  const hash = useSyncExternalStore(
    subscribeLocation,
    () => location.hash,
    () => "",
  );
  const target = askOfHash(hash);
  const targetShown = target !== null && asks.some((a) => a.ask === target);
  const targetAnswered = target !== null && answered.some((a) => a.ask === target);
  useEffect(() => {
    if (target === null) return;
    setToggled((now) => {
      if (!now.has(target)) return now;
      const next = new Map(now);
      next.delete(target);
      return next;
    });
  }, [target]);
  // An ask the location names that was already answered when the page came to
  // it shows the past asks; one seen waiting and then answered here does not
  // (its answer moves it under the fold, which stays shut). The ref holds the
  // last target seen waiting, so a later move back to it opens the fold.
  const waitedTarget = useRef<number | null>(null);
  useEffect(() => {
    if (target !== null && waiting.some((a) => a.ask === target)) waitedTarget.current = target;
  });
  const pastTarget = targetAnswered && waitedTarget.current !== target ? target : null;
  useEffect(() => {
    if (pastTarget !== null) setPastShown(true);
  }, [pastTarget]);
  // Brought into view once, when it is drawn: hiding and showing the past
  // asks again does not pull the page back to it.
  const scrolledTo = useRef<number | null>(null);
  const targetDrawn = targetShown && (!targetAnswered || pastShown);
  useEffect(() => {
    if (target === null) scrolledTo.current = null;
    if (!targetDrawn || scrolledTo.current === target) return;
    scrolledTo.current = target;
    list.current?.querySelector(`#ask-${target}`)?.scrollIntoView({ block: "start" });
  }, [target, targetDrawn]);

  if (asks.length === 0) return <section data-main-asks="" />;

  const oldest = waiting[0]?.ask;
  const first = targetShown ? target : oldest;
  const expanded = (ask: AskView): boolean => toggled.get(ask.ask) ?? ask.ask === first;
  const toggle = (ask: AskView): void =>
    setToggled((now) => new Map(now).set(ask.ask, !expanded(ask)));
  const sent = (ask: AskView) => (): void => {
    setSending((now) => {
      const next = new Set(now);
      next.delete(ask.ask);
      return next;
    });
    setAnsweredHere(ask.ask);
    void model.refresh();
  };
  const sendingOf = (ask: AskView) => (): void =>
    setSending((now) => (now.has(ask.ask) ? now : new Set(now).add(ask.ask)));
  const flags = model.data?.flags;
  const ended = flags !== undefined && (flags.finished !== null || flags.abandoned !== null);

  const item = (ask: AskView) => (
    <Ask
      key={ask.ask}
      environment={environment}
      effort={effort}
      ask={ask}
      waits={waits(ask)}
      open={expanded(ask)}
      onToggle={() => toggle(ask)}
    >
      {ask.kind === "secret" ? (
        <SecretCard
          environment={environment}
          effort={effort}
          ask={ask}
          connection={connection}
          offline={offline !== null}
          ended={ended}
          onSent={sent(ask)}
        />
      ) : (
        <AskCard
          environment={environment}
          effort={effort}
          ask={ask}
          connection={connection}
          offline={offline !== null}
          prepared={prepared.rows.get(String(ask.ask))}
          onPreparedChange={prepared.reload}
          dropPrepared={() => deletePrepared(environment, effort, String(ask.ask))}
          onSending={sendingOf(ask)}
          onSent={sent(ask)}
          onClosed={sent(ask)}
          readOnly={!waits(ask)}
        />
      )}
    </Ask>
  );

  return (
    <section ref={list} className="ask-section" aria-labelledby="main-asks-label" data-main-asks="">
      <header className="ask-section-head">
        <h2 className="ask-section-label" id="main-asks-label">
          Main asks you
        </h2>
        <Count n={waiting.length} label="waiting" />
        {offline === null ? null : (
          <OfflineChip since={offline.since} needsRelease={offline.needsRelease} />
        )}
      </header>
      {waiting.length === 0 ? null : (
        <div className="ask-list" data-ask-list="waiting">
          {waiting.map(item)}
        </div>
      )}
      {answered.length === 0 ? null : (
        <>
          <button
            type="button"
            className="ask-past-toggle"
            aria-expanded={pastShown}
            aria-controls="main-asks-answered"
            onClick={() => setPastShown((now) => !now)}
            data-ask-past-toggle=""
          >
            {pastShown ? "Hide past asks" : `Show past asks (${answered.length})`}
          </button>
          <div
            className="ask-list ask-list-answered"
            id="main-asks-answered"
            hidden={!pastShown}
            data-ask-list="answered"
          >
            {answered.map(item)}
          </div>
        </>
      )}
    </section>
  );
}

/** One ask: its line, which folds and unfolds it, and its Card when unfolded. */
function Ask({
  environment,
  effort,
  ask,
  waits,
  open,
  onToggle,
  children,
}: {
  environment: EnvironmentId;
  effort: EffortId;
  ask: AskView;
  /** It waits on Bernardo (`waitsOnYou`, or its answer from here did not reach main). */
  waits: boolean;
  open: boolean;
  onToggle: () => void;
  children: ReactNode;
}) {
  const bodyId = `ask-${ask.ask}-card`;
  const hasCard = ask.card !== null;
  return (
    <article
      className={["ask", waits ? "ask-waits" : null, open && hasCard ? "ask-open" : null]
        .filter(Boolean)
        .join(" ")}
      aria-label={`Ask ${ask.ask}`}
      id={`ask-${ask.ask}`}
      data-ask={ask.ask}
      data-ask-waits={waits ? "" : undefined}
      data-expanded={open && hasCard ? "" : undefined}
    >
      <button
        type="button"
        className="ask-line"
        aria-expanded={hasCard ? open : undefined}
        aria-controls={hasCard && open ? bodyId : undefined}
        disabled={!hasCard}
        onClick={onToggle}
        data-ask-toggle=""
      >
        <Icon name={KIND_ICONS[ask.kind]} />
        <span className="ask-id mono">ask {ask.ask}</span>
        <AskKindChip kind={ask.kind} />
        <span className="ask-line-main">
          <span className={open && hasCard ? "ask-title ask-title-open" : "ask-title"}>
            {ask.card?.title ?? "A Legacy ask: its content stays in main's conversation"}
          </span>
          <span className="ask-meta" data-ask-stops="">
            {ask.ticket === null ? "stops every new dispatch" : `stops ${ask.ticket}`}
          </span>
          <span className="ask-meta" title={new Date(ask.since).toISOString()}>
            {ageText(Date.now() - ask.since)}
          </span>
        </span>
        {hasCard ? <Icon name={open ? "chevron-down" : "chevron-right"} /> : null}
      </button>
      {waits ? null : <Outcome environment={environment} effort={effort} ask={ask} />}
      {open && hasCard ? (
        <div className="ask-card" id={bodyId}>
          {children}
        </div>
      ) : null}
    </article>
  );
}

/** What became of an ask that no longer waits on Bernardo, in one line. */
function Outcome({
  environment,
  effort,
  ask,
}: {
  environment: EnvironmentId;
  effort: EffortId;
  ask: AskView;
}) {
  if (ask.leftOpen) {
    return (
      <p className="ask-outcome" data-ask-left-open="">
        {LEFT_OPEN}
      </p>
    );
  }
  const status = ask.status;
  if (status.kind === "open") {
    const secret = ask.secret;
    if (secret === null || secret.kind === "empty") return null;
    return (
      <p className="ask-outcome" data-ask-status="open">
        <Icon name={secret.kind === "stored" ? "lock" : "trash-2"} />
        <span>
          {secret.kind === "stored"
            ? `Secret kept since ${timeText(secret.at)}: main was told where`
            : `Secret deleted ${timeText(secret.at)}, once main took it`}
        </span>
      </p>
    );
  }
  const answer = status.answer;
  let words: ReactNode = null;
  if (answer?.kind === "text") {
    words = <span data-ask-answer="text">“{answer.text}”</span>;
  } else if (answer?.kind === "option") {
    const text = ask.md?.options.find((o) => o.letter === answer.option)?.text;
    words = (
      <span data-ask-answer={answer.option}>
        <span className="mono">{answer.option}</span>
        {text === undefined ? null : (
          <>
            {JOIN}
            <MdView tree={text} environment={environment} effort={effort} inline links={false} />
          </>
        )}
      </span>
    );
  }
  return (
    <p className="ask-outcome" data-ask-status={status.kind}>
      <Icon name="check" />
      {status.kind === "sent" ? (
        <span>Sent to main at {timeText(status.at)}</span>
      ) : (
        <span>Answered at {timeText(status.at)}</span>
      )}
      {words === null ? null : <span className="ask-outcome-words">{words}</span>}
      {status.kind === "closed" && status.via.kind === "conversation" ? (
        <ViaConversationChip />
      ) : (
        <span className="ask-meta" data-ask-via="log">
          on the Board, ask log line {status.kind === "sent" ? status.n : logLine(status.via)}
        </span>
      )}
    </p>
  );
}

/** The ask log line an answer came by. */
function logLine(via: AskVia): number | null {
  return via.kind === "log" ? via.n : null;
}
