// One Card of a room (ADR 0003, 0007, 0028; spec "The room"): its id and
// Round, its status, the "updated" and "ADR-worthy" chips, the title and
// body, the lettered options with the recommended one marked, the room's
// recommendation and its why, the Cards it depends on, and the recorded
// answer ("via conversation" when typed in the room's conversation). Every
// piece of agent prose renders from its safe tree through MdView (ticket 77);
// an option's pictures sit under its button, and any image opens full size
// through ImageViewer. Ported from matt-board's `web/src/views/room/Card.tsx`,
// `ChangedItem.tsx`, `ExploreTable.tsx` and `ResolutionCard.tsx`.
//
// - The actions stage, never send: accept the recommendation, pick an option,
//   answer in his own words, defer, ask the room to explore, reopen an
//   answered Card. The staged answer shows on the Card in the pending-action
//   lime, with Unstage.
// - The last lettered option is the own-words text box (ADR 0028): he types
//   in place, it grows with the text, and Enter (or leaving the box) stages
//   his words; staged, it takes the lime like any chosen option. A refused
//   staging (a credential-looking answer, ADR 0005) says why on the Card and
//   gives his words back to the box.
// - A read-only room, an answered Card and a Card in a Send the room has not
//   handled show no staging controls (an answered Card keeps Reopen).
// - Each Card draws the Send state the daemon serves (ADR 0046; CHIP-3), in
//   place: sent (his option working blue with "your answer · sent", the
//   others and the recommendation dimmed, the blue `sent` chip, the foot
//   `Send #3 · queued` or `… with the room since 14:02`, locked); taken in
//   (his option done teal with "✓ your answer", `Answered in Send #3 · taken
//   in 14:03` with Reopen); asked back (amber `open` again, a quiet "you sent
//   this in #3", `Send #3 handled · the room asked back in the thread`);
//   continued (answered, `continued in 3.1`). Lime is only what he has not
//   sent: never an answered option. On Send his option turns from lime to
//   blue in 180 ms (instant under reduced motion).
// - The recommended option has a 3 px fg left edge, the neutral
//   `recommended` Chip and the room's why inside it; the separate
//   recommendation block is only for a recommendation naming no option.
// - While the Environment is offline (VW-4; ADR 0034) nothing stages: an
//   answer (an option, the recommendation, his own words) is prepared on this
//   device instead (`PreparedAnswer`), and every other control shows,
//   disabled. When the Environment is back the Card shows the prepared answer
//   ready, and nothing is written until he stages it; if the Card changed
//   meanwhile it offers Keep (stage it against the Card now) or Drop.
// - A Card the room explored shows its pros/cons table under the options. The
//   Resolution card shows its decision, ADR (or "no ADR, terms only"), terms
//   and Wrap-up assumptions instead of a recommendation; "Accept resolution"
//   stages an accept on it.
// - An item staged on this Card that has since changed shows here
//   (`ChangedItem`, passed in `extra`): "Card changed since you staged this",
//   what changed, the Card as it was, and Keep or Drop.

import {
  type FormEvent,
  Fragment,
  type KeyboardEvent,
  type ReactNode,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import type { AnswerChoice } from "../../generated/AnswerChoice";
import type { Card as CardModel } from "../../generated/Card";
import type { CardId } from "../../generated/CardId";
import type { CardMd } from "../../generated/CardMd";
import type { CardSendState } from "../../generated/CardSendState";
import type { CardSnapshot } from "../../generated/CardSnapshot";
import type { CardView } from "../../generated/CardView";
import type { ChangedItem as ChangedFlag } from "../../generated/ChangedItem";
import type { EffortId } from "../../generated/EffortId";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { SnapshotField } from "../../generated/SnapshotField";
import type { StagedCard } from "../../generated/StagedCard";
import type { StagedItems } from "../../generated/StagedItems";
import {
  ANSWERED_IN,
  ASKED_BACK,
  CONTINUED_IN,
  JOIN,
  LABEL_JOIN,
  SEND_FOOT_QUEUED,
  SEND_FOOT_WITH_THE_ROOM,
  SEND_HANDLED,
  SEND_NUMBER,
  SPACE,
  TAKEN_IN,
  YOU_SENT_THIS_IN,
  YOUR_ANSWER,
  YOUR_ANSWER_SENT,
} from "../../generated/words";
import { ImageGallery, imagesOf, MdView, mdToText } from "../../markdown/MdView";
import { Button } from "../../ui/Button";
import { type CardShownState, CardStatusChip } from "../../ui/CardStatusChip";
import { Chip } from "../../ui/Chip";
import { Icon } from "../../ui/Icon";
import { timeText } from "../../ui/time";
import { ViaConversationChip } from "../../ui/ViaConversationChip";
import {
  cardName,
  changedFields,
  type EditHooks,
  stageAnswer,
  toggleFlag,
  unstage,
} from "./useStaged";

/** An answer prepared on this device while the Environment was offline. */
export interface PreparedAnswer {
  readonly choice: AnswerChoice;
  /** The Card as it was when prepared. */
  readonly snapshot: CardSnapshot;
  /** When it was prepared. */
  readonly at: number;
}

/** The letter after the Card's last option: the own-words option's; none past Z. */
export function ownLetter(letters: readonly string[]): string | null {
  const last = letters.at(-1);
  if (last === undefined) return "A";
  const next = last.charCodeAt(0) + 1;
  return next > "Z".charCodeAt(0) ? null : String.fromCharCode(next);
}

export interface CardProps {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
  readonly view: CardView;
  /** Every Card of the room (names for depends-on links). */
  readonly cards: readonly CardView[];
  /** What is staged on this Card, if anything. */
  readonly staged: StagedCard | undefined;
  /** Wrap up is staged and takes this Card's recommendation. */
  readonly wrapped: boolean;
  /** The room is read-only (resolved, dropped ticket, Finished or Legacy effort). */
  readonly readOnly: boolean;
  /** Nothing stages (the Environment is not online, or a Send is in flight): the controls show, disabled. */
  readonly disabled: boolean;
  /** The Environment is offline. */
  readonly offline: boolean;
  /** The Environment is offline and nothing is in flight: an answer is prepared on this device instead. */
  readonly canPrepare: boolean;
  /** The answer prepared for this Card on this device, if any. */
  readonly prepared: PreparedAnswer | null;
  /** Keep `choice` on this device (the Environment is offline); answers whether it was kept. */
  readonly onPrepare: (choice: AnswerChoice) => Promise<boolean>;
  /** Forget the prepared answer. */
  readonly onDropPrepared: () => void;
  /** His own-words draft for this Card (kept by the page while he moves between Cards); undefined follows what is staged. */
  readonly draft: string | undefined;
  readonly onDraft: (text: string | undefined) => void;
  readonly onEdit: (
    fn: (items: StagedItems) => StagedItems,
    card?: CardId,
    hooks?: EditHooks,
  ) => boolean;
  /** The last staging refusal of this Card's, one line. */
  readonly refusal: string | null;
  /** Go to another Card (a depends-on link). */
  readonly onGo: (id: string) => void;
  /** Parts the page adds inside the Card, before its actions (the changed items). */
  readonly extra?: ReactNode;
}

export function Card(props: CardProps) {
  const { view } = props;
  if (view.kind === "broken") {
    return (
      <article
        className="room-card room-card-broken"
        aria-label={`Card ${view.id}`}
        data-card={view.id}
        data-card-broken=""
      >
        <header className="card-head">
          <span className="card-id mono">{view.id}</span>
        </header>
        <p className="card-error">
          <Icon name="triangle-alert" />
          <span>
            The Board can't use this Card{LABEL_JOIN}
            {view.broken.error}
          </span>
        </p>
      </article>
    );
  }
  // A body from a Release before the field carries none (API-7).
  return <AnswerCard {...props} card={view.card} md={view.md} send={view.send ?? null} />;
}

/** The option letter an answer chooses: its option, or the recommended one on an accept. */
function letterOf(card: CardModel, choice: AnswerChoice | null): string | null {
  if (choice === null) return null;
  if (choice.kind === "option") return choice.option;
  if (choice.kind === "accept") return card.recommendation?.option ?? null;
  return null;
}

/** Wrap up's answer on a Card it covers: the recommendation. */
const ACCEPT: AnswerChoice = { kind: "accept" };

/**
 * Where an answer showed in lime before its Send: its option's letter, or his
 * own words (the own-words box). An accept naming no option (the Resolution
 * card, a recommendation naming none) was never lime, so it has no place and
 * never turns from lime to blue (ADR 0046: the recommendation is never lime).
 */
function placeOf(card: CardModel, choice: AnswerChoice | null): string | null {
  if (choice === null) return null;
  return letterOf(card, choice) ?? (choice.kind === "text" ? WORDS_PLACE : null);
}

/** The place of his own words, staged in the own-words box. */
const WORDS_PLACE = "words";

/** How an option carries what became of his answer (ADR 0046). */
type OptionMark = "sent" | "taken-in" | "asked-back";

/** `Send #3`. */
function sendName(n: number): string {
  return `${SEND_NUMBER}${n}`;
}

/** The staged answer, in words: the option with its text, the recommendation, or his own words. */
function stagedAnswerText(card: CardModel, choice: AnswerChoice): string {
  if (choice.kind === "text") return choice.text;
  if (choice.kind === "option") {
    const o = card.options.find((x) => x.letter === choice.option);
    return `Option ${choice.option}${o === undefined ? "" : `${LABEL_JOIN}${o.text}`}`;
  }
  if (card.resolution !== null) return "Accept the resolution";
  const rec = card.recommendation;
  if (rec === null) return "The recommendation";
  return `The recommendation${rec.option === null ? "" : `, ${rec.option}`}${LABEL_JOIN}${rec.text}`;
}

function AnswerCard({
  environment,
  effort,
  card,
  md,
  cards,
  staged,
  wrapped,
  send,
  readOnly,
  disabled,
  offline,
  canPrepare,
  prepared,
  onPrepare,
  onDropPrepared,
  draft,
  onDraft,
  onEdit,
  refusal,
  onGo,
  extra,
}: CardProps & { card: CardModel; md: CardMd; send: CardSendState | null }) {
  const box = useRef<HTMLTextAreaElement>(null);
  const [typingWords, setTypingWords] = useState(false);
  // His words could not be kept (prepared or staged): they stay in the box, and the Card says why.
  const [notKept, setNotKept] = useState(false);
  const resolution = card.resolution !== null;
  const answered = card.status === "answered";
  const sent = send?.kind === "sent" ? send : null;
  const locked = readOnly || sent !== null || answered;
  const rec = card.recommendation;
  // The recommendation sits in its option; its own block only when it names none.
  const recInOption = rec?.option != null && card.options.some((o) => o.letter === rec.option);
  const stagedChoice = staged?.answer?.choice ?? null;
  // What the Card holds as his: an answer prepared on this device, else the staged one.
  // Online the prepared answer waits in its own line; the options show what is staged.
  const mineChoice = offline ? (prepared?.choice ?? stagedChoice) : stagedChoice;
  const mineWords = mineChoice?.kind === "text" ? mineChoice.text : "";
  const words = draft ?? mineWords;
  // An answer is staged, or prepared while offline.
  const answerOff = disabled && !canPrepare;

  // What goes in his next Send on this Card: his staged answer, else Wrap up's
  // recommendation.
  const pendingChoice = stagedChoice ?? (wrapped ? ACCEPT : null);
  // The option shown as chosen in lime: only what is prepared or staged (by
  // hand or by Wrap up), never what he sent or what was answered (ADR 0046).
  const chosen = locked ? null : letterOf(card, mineChoice ?? (wrapped ? ACCEPT : null));
  // What became of his answer: sent (blue), taken in (teal), asked back (a quiet trace).
  const sentChoice = sent?.answer ?? null;
  const takenChoice = answered ? (card.answer?.choice ?? null) : null;
  const askedChoice = send?.kind === "asked-back" ? send.answer : null;
  const marks = new Map<string, OptionMark>();
  const sentLetter = letterOf(card, sentChoice);
  const takenLetter = sent === null ? letterOf(card, takenChoice) : null;
  const askedLetter = letterOf(card, askedChoice);
  if (askedLetter !== null) marks.set(askedLetter, "asked-back");
  if (takenLetter !== null) marks.set(takenLetter, "taken-in");
  if (sentLetter !== null) marks.set(sentLetter, "sent");
  // The other options and the recommendation dim while his answer is sent or
  // taken in; a deferred Card's options all dim (ADR 0046).
  const dims =
    sentChoice !== null || (sent === null && (takenChoice !== null || card.status === "deferred"));
  const own = ownLetter(card.options.map((o) => o.letter));
  const shown: CardShownState = sent !== null ? "sent" : card.status;

  // On Send his answer turns from lime to blue (ADR 0046): where it was
  // staged last (an option, or his words), by hand or by Wrap up, once this
  // Card is seen turning sent.
  const lastStaged = useRef<string | null>(null);
  const wasSent = useRef(sent !== null);
  const [entering, setEntering] = useState<string | null>(null);
  const stagedPlace = placeOf(card, pendingChoice);
  const sentPlace = placeOf(card, sentChoice);
  useEffect(() => {
    if (stagedPlace !== null) lastStaged.current = stagedPlace;
  }, [stagedPlace]);
  useEffect(() => {
    if (
      sent !== null &&
      !wasSent.current &&
      sentPlace !== null &&
      sentPlace === lastStaged.current
    ) {
      setEntering(sentPlace);
    }
    wasSent.current = sent !== null;
  }, [sent, sentPlace]);

  // The own-words box grows with its text.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `words` is what changes its height.
  useLayoutEffect(() => {
    const el = box.current;
    if (el === null) return;
    el.style.height = "auto";
    el.style.height = `${el.scrollHeight}px`;
  }, [words]);

  const stage = (choice: AnswerChoice): void => {
    setNotKept(false);
    if (canPrepare) {
      void onPrepare(choice).then((kept) => setNotKept(!kept));
    } else onEdit((items) => stageAnswer(items, card, choice), card.id);
  };
  const flag = (f: "defer" | "explore" | "reopen"): void => {
    onEdit((items) => toggleFlag(items, card, f), card.id);
  };

  /** Stages what the box holds, if it differs from what is staged; an emptied box unstages his words. */
  const commitWords = (): void => {
    if (draft === undefined) return;
    const text = draft.trim();
    if (text === mineWords.trim()) {
      onDraft(undefined);
      return;
    }
    // Offline, his words are prepared on this device (an emptied box forgets
    // them); the box lets go of them only once they are kept.
    if (canPrepare) {
      if (text === "") {
        if (prepared?.choice.kind === "text") onDropPrepared();
        onDraft(undefined);
        return;
      }
      const words = draft;
      void onPrepare({ kind: "text", text }).then((kept) => {
        setNotKept(!kept);
        if (kept) onDraft(undefined);
        else onDraft(words);
      });
      return;
    }
    // An edit not taken (the Environment went offline, a Send is on its way)
    // keeps the draft: his words never leave the box unstaged.
    if (text === "") {
      const unstaged =
        stagedChoice?.kind !== "text" ||
        onEdit((items) => unstage(items, { kind: "answer", card: card.id }), card.id);
      if (unstaged) onDraft(undefined);
      return;
    }
    // His words leave the draft once staged, and come back if the daemon refuses them.
    const taken = onEdit((items) => stageAnswer(items, card, { kind: "text", text }), card.id, {
      onRefused: () => onDraft(draft),
    });
    setNotKept(!taken);
    if (taken) onDraft(undefined);
  };
  const onWordsKey = (event: KeyboardEvent<HTMLTextAreaElement>): void => {
    if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
    event.preventDefault();
    // Staged, the box lets go of the keyboard, so J/K and the number keys work at once.
    box.current?.blur();
  };
  const onSubmit = (event: FormEvent): void => event.preventDefault();

  // In use, the own-words option takes the lime like any chosen option: while
  // he types his words in it, and once they are staged. Words given back by a
  // refusal sit in the box unstaged, without it.
  const ownChosen =
    (typingWords && words.trim() !== "") || (mineChoice?.kind === "text" && draft === undefined);

  return (
    <article
      className={["room-card", resolution ? "room-card-resolution" : null]
        .filter(Boolean)
        .join(" ")}
      aria-label={resolution ? "Resolution card" : `Card ${card.id}`}
      data-card={card.id}
      data-card-resolution={resolution ? "" : undefined}
    >
      <header className="card-head">
        {resolution ? (
          <Chip tone="done" data-card-id={card.id}>
            Resolution card
          </Chip>
        ) : (
          <span className="card-id mono" data-card-id={card.id}>
            {card.id}
          </span>
        )}
        <span className="card-round" data-card-round={card.round}>
          Round {card.round}
        </span>
        <span className="card-head-chips">
          {card.updated && !locked ? (
            <Chip
              tone="waiting-outline"
              title="The recommendation changed since you last looked"
              data-card-updated=""
            >
              updated
            </Chip>
          ) : null}
          {card.durable ? (
            <Chip tone="outline" title="The room marks this answer ADR-worthy" data-card-durable="">
              ADR-worthy
            </Chip>
          ) : null}
          {/* In a read-only room nothing is open to him: no chip invites an answer. */}
          {readOnly && (shown === "open" || shown === "reopened") ? null : (
            <CardStatusChip status={shown} />
          )}
        </span>
      </header>

      <h2 className="card-title" data-card-title="">
        <MdView tree={md.title} environment={environment} effort={effort} inline />
      </h2>
      {md.body.children.length > 0 ? (
        <div className="card-body" data-card-body="">
          <MdView tree={md.body} environment={environment} effort={effort} />
        </div>
      ) : null}
      <ResolutionFields environment={environment} effort={effort} card={card} md={md} />

      {card.options.length > 0 || !locked ? (
        <form className="card-options" onSubmit={onSubmit}>
          <fieldset className="card-options-set" disabled={answerOff}>
            <legend className="visually-hidden">Options</legend>
            {card.options.map((o, i) => {
              const text = md.options[i]?.text;
              const recommended = rec?.option === o.letter;
              const isChosen = chosen === o.letter && !ownChosen;
              const mark = marks.get(o.letter) ?? null;
              const dim = dims && mark !== "sent" && mark !== "taken-in";
              const content = (
                <>
                  <span className="card-option-letter mono">{o.letter}</span>
                  <span className="card-option-body">
                    <span className="card-option-text">
                      {text === undefined ? (
                        o.text
                      ) : (
                        <MdView
                          tree={text}
                          environment={environment}
                          effort={effort}
                          inline
                          links={false}
                        />
                      )}
                    </span>
                    <span className="card-option-tags">
                      {recommended ? (
                        <Chip title="The room recommends this option" data-option-recommended="">
                          <Icon name="thumbs-up" />
                          recommended
                        </Chip>
                      ) : null}
                      {mark === null ? null : <OptionMarkTag mark={mark} send={send} />}
                    </span>
                    {recommended && md.recommendation !== null ? (
                      <MdView
                        tree={md.recommendation.why}
                        environment={environment}
                        effort={effort}
                        className="card-option-why"
                      />
                    ) : null}
                  </span>
                </>
              );
              const label = `${o.letter} ${text === undefined ? o.text : mdToText(text)}${recommended ? " (recommended)" : ""}`;
              // The option's pictures sit under it, each opening full size; its button shows their alt text.
              const pictures = (
                <ImageGallery
                  images={text === undefined ? [] : imagesOf(text)}
                  environment={environment}
                  effort={effort}
                  className="card-option-images"
                  label={`Option ${o.letter}`}
                />
              );
              const attrs = {
                className: "card-option",
                "data-card-option": o.letter,
                "data-chosen": isChosen ? "" : undefined,
                "data-recommended": recommended ? "" : undefined,
                "data-option-mark": mark ?? undefined,
                "data-dim": dim ? "" : undefined,
                "data-entering": mark === "sent" && entering === o.letter ? "" : undefined,
              };
              return (
                <Fragment key={o.letter}>
                  {locked ? (
                    <div {...attrs}>{content}</div>
                  ) : (
                    <button
                      type="button"
                      {...attrs}
                      aria-label={label}
                      aria-pressed={isChosen}
                      onClick={() => stage({ kind: "option", option: o.letter })}
                    >
                      {content}
                    </button>
                  )}
                  {pictures}
                </Fragment>
              );
            })}
            {locked ? null : (
              <label
                className="card-option card-own"
                data-card-own={own ?? ""}
                data-chosen={ownChosen ? "" : undefined}
              >
                {own === null ? null : <span className="card-option-letter mono">{own}</span>}
                <Icon name="pen-line" />
                <textarea
                  ref={box}
                  className="card-own-text"
                  rows={1}
                  maxLength={20_000}
                  placeholder={resolution ? "Push back in your own words…" : "Your own answer…"}
                  aria-label="Answer in your own words"
                  value={words}
                  onChange={(event) => {
                    setNotKept(false);
                    onDraft(event.target.value);
                  }}
                  onKeyDown={onWordsKey}
                  onFocus={() => setTypingWords(true)}
                  onBlur={() => {
                    setTypingWords(false);
                    commitWords();
                  }}
                  data-card-own-text=""
                />
              </label>
            )}
          </fieldset>
        </form>
      ) : null}

      <ExploreTable environment={environment} effort={effort} card={card} md={md} />

      <MineWords
        card={card}
        send={send}
        sentChoice={sentChoice}
        entering={entering === WORDS_PLACE}
      />

      {!resolution && rec !== null && md.recommendation !== null && !recInOption ? (
        <div className="card-rec" data-card-recommendation="" data-dim={dims ? "" : undefined}>
          <p className="card-rec-text">
            <strong>
              Recommendation{rec.option === null ? "" : ` ${rec.option}`}
              {LABEL_JOIN}
            </strong>
            <MdView
              tree={md.recommendation.text}
              environment={environment}
              effort={effort}
              inline
            />
          </p>
          <MdView
            tree={md.recommendation.why}
            environment={environment}
            effort={effort}
            className="card-rec-why"
          />
        </div>
      ) : null}

      {card.dependsOn.length > 0 ? (
        <p className="card-deps">
          <span className="card-deps-label">Depends on</span>
          {card.dependsOn.map((d) => (
            <Button
              key={d}
              size="sm"
              className="mono"
              aria-label={`Depends on ${cardName(d, cards)}`}
              onClick={() => onGo(d)}
              data-card-dep={d}
            >
              {cardName(d, cards)}
            </Button>
          ))}
        </p>
      ) : null}

      {/* An answer of a Send taken in on an option: the option and the foot say it. Else the
          answer shows here, with where it came from (via conversation, by Wrap up). */}
      {(send?.kind === "taken-in" || send?.kind === "continued-in") &&
      takenLetter !== null &&
      card.answer?.via.kind === "send" ? null : (
        <RecordedAnswer environment={environment} effort={effort} card={card} md={md} />
      )}
      {locked || staged?.answer == null ? null : (
        <section className="card-staged" aria-label="Staged answer" data-card-staged-answer="">
          <Icon name="check" />
          <div className="card-staged-text">
            <span className="card-staged-label">Staged for your next Send</span>
            <p className="card-staged-words">{stagedAnswerText(card, staged.answer.choice)}</p>
          </div>
          <Button
            size="sm"
            variant="ghost"
            disabled={disabled}
            onClick={() => onEdit((items) => unstage(items, { kind: "answer", card: card.id }))}
            data-card-unstage=""
          >
            Unstage
          </Button>
        </section>
      )}
      {wrapped && !locked ? (
        <p className="card-note" data-card-wrapped="">
          <Icon name="check" />
          <span>Wrap up takes the room's recommendation here.</span>
        </p>
      ) : null}
      {prepared === null ? null : (
        <PreparedLine
          card={card}
          prepared={prepared}
          locked={locked}
          offline={offline}
          busy={disabled}
          onStage={() => {
            const choice = prepared.choice;
            // Written, it is staged: the prepared copy goes. Already staged as
            // it is (the edit changes nothing), it goes at once.
            const taken = onEdit((items) => stageAnswer(items, card, choice), card.id, {
              onWritten: onDropPrepared,
            });
            if (!taken && !disabled) onDropPrepared();
          }}
          onDrop={onDropPrepared}
        />
      )}
      {extra}

      {locked ? null : (
        <div className="card-actions">
          {rec === null && !resolution ? null : (
            <Button
              disabled={answerOff}
              pressed={mineChoice?.kind === "accept"}
              onClick={() => stage({ kind: "accept" })}
              data-card-accept={resolution ? "resolution" : "recommendation"}
            >
              <Icon name="check" />
              {resolution ? "Accept resolution" : "Accept recommendation"}
            </Button>
          )}
          {resolution ? null : (
            <>
              <Button
                pressed={staged?.defer != null}
                disabled={disabled}
                onClick={() => flag("defer")}
                data-card-defer=""
              >
                <Icon name="clock" />
                {staged?.defer != null ? "Undo defer" : "Defer"}
              </Button>
              {card.explore === null ? (
                <Button
                  pressed={staged?.explore != null}
                  disabled={disabled}
                  title="Ask the room for a pros/cons table"
                  onClick={() => flag("explore")}
                  data-card-explore=""
                >
                  {staged?.explore != null ? "Undo explore" : "Explore"}
                </Button>
              ) : null}
            </>
          )}
        </div>
      )}
      {send === null && !(answered && !resolution && !readOnly) ? null : (
        <div className="card-foot" data-card-foot={send?.kind ?? "answered"}>
          {send === null ? null : <SendFoot send={send} cards={cards} onGo={onGo} />}
          {answered && !resolution && !readOnly && sent === null ? (
            <Button
              size="sm"
              pressed={staged?.reopen != null}
              disabled={disabled}
              onClick={() => flag("reopen")}
              data-card-reopen=""
            >
              <Icon name="rotate-ccw" />
              {staged?.reopen != null ? "Undo reopen" : "Reopen"}
            </Button>
          ) : null}
        </div>
      )}
      {!notKept || locked ? null : (
        <p className="card-refusal" role="alert" data-card-not-kept="">
          <Icon name="triangle-alert" />
          <span>
            Not kept: nothing can be staged or prepared while the Environment reconnects. Your
            answer stays here; choose it again once it answers.
          </span>
        </p>
      )}
      {refusal === null || locked ? null : (
        <p className="card-refusal" role="alert" data-card-refusal="">
          <Icon name="triangle-alert" />
          <span>{refusal}</span>
        </p>
      )}
    </article>
  );
}

/** His option's tag: "your answer · sent", "✓ your answer", or "you sent this in #3". */
function OptionMarkTag({ mark, send }: { mark: OptionMark; send: CardSendState | null }) {
  if (mark === "sent") {
    return (
      <span className="card-option-mark" data-option-mark-tag="sent">
        <Icon name="send" />
        {YOUR_ANSWER_SENT}
      </span>
    );
  }
  if (mark === "taken-in") {
    return (
      <span className="card-option-mark" data-option-mark-tag="taken-in">
        <Icon name="check" />
        {YOUR_ANSWER}
      </span>
    );
  }
  return (
    <span className="card-option-mark" data-option-mark-tag="asked-back">
      <Icon name="send" />
      {YOU_SENT_THIS_IN}
      {send?.kind === "asked-back" ? ` #${send.n}` : ""}
    </span>
  );
}

/**
 * His answer that names no option (his own words, or a recommendation naming
 * none), while it is sent or after the room asked back on it: the options
 * cannot carry it, so it shows under them.
 */
function MineWords({
  card,
  send,
  sentChoice,
  entering,
}: {
  card: CardModel;
  send: CardSendState | null;
  sentChoice: AnswerChoice | null;
  /** It just turned sent: from lime to blue in 180 ms. */
  entering: boolean;
}) {
  const asked = send?.kind === "asked-back" ? send : null;
  const choice = sentChoice ?? asked?.answer ?? null;
  if (choice === null || letterOf(card, choice) !== null) return null;
  const words = stagedAnswerText(card, choice);
  const kind = asked === null ? "sent" : "asked-back";
  return (
    <p
      className="card-mine"
      data-card-mine={kind}
      data-entering={entering && kind === "sent" ? "" : undefined}
    >
      <span className="card-mine-head" data-card-mine-head={kind}>
        <Icon name="send" />
        <span>
          {asked === null ? YOUR_ANSWER_SENT : `${YOU_SENT_THIS_IN} #${asked.n}`}
          {LABEL_JOIN}
        </span>
      </span>
      <span className="card-mine-words">{words}</span>
    </p>
  );
}

/**
 * Where his Send on this Card stands (ADR 0046): `Send #3 · queued`, `Send #3
 * · with the room since 14:02`, `Answered in Send #3 · taken in 14:03`, `Send
 * #3 handled · the room asked back in the thread`, or `continued in 3.1`.
 */
function SendFoot({
  send,
  cards,
  onGo,
}: {
  send: CardSendState;
  cards: readonly CardView[];
  onGo: (id: string) => void;
}) {
  switch (send.kind) {
    case "sent":
      return (
        <p className="card-foot-line" data-card-foot-line="">
          <Icon name={send.delivered === null ? "clock" : "send"} />
          <span>
            {sendName(send.n)}
            {JOIN}
            {send.delivered === null
              ? SEND_FOOT_QUEUED
              : `${SEND_FOOT_WITH_THE_ROOM}${SPACE}${timeText(send.delivered)}`}
          </span>
        </p>
      );
    case "taken-in":
      return (
        <p className="card-foot-line" data-card-foot-line="">
          <Icon name="check" />
          <span>
            {ANSWERED_IN}
            {SPACE}
            {sendName(send.n)}
            {JOIN}
            {TAKEN_IN}
            {SPACE}
            {timeText(send.at)}
          </span>
        </p>
      );
    case "asked-back":
      return (
        <p className="card-foot-line" data-card-foot-line="">
          <Icon name="rotate-ccw" />
          <span>
            {sendName(send.n)}
            {SPACE}
            {SEND_HANDLED}
            {JOIN}
            {ASKED_BACK}
          </span>
        </p>
      );
    case "continued-in":
      return (
        <p className="card-foot-line" data-card-foot-line="">
          <Icon name="check" />
          <span>{CONTINUED_IN}</span>
          <Button
            size="sm"
            className="mono"
            aria-label={`${CONTINUED_IN} ${cardName(send.card, cards)}`}
            onClick={() => onGo(send.card)}
            data-card-continued={send.card}
          >
            {cardName(send.card, cards)}
          </Button>
        </p>
      );
  }
}

/**
 * An answer prepared on this device while the Environment was offline (ADR
 * 0034: "nothing leaves by itself"). Offline it waits, with Discard. Back
 * online it shows ready with "Stage it" and Discard; on a Card that changed
 * since (or no longer takes an answer) it names what changed and offers Keep
 * (stage it against the Card as it is now) when it still fits, or Drop.
 */
function PreparedLine({
  card,
  prepared,
  locked,
  offline,
  busy,
  onStage,
  onDrop,
}: {
  card: CardModel;
  prepared: PreparedAnswer;
  /** The Card no longer takes an answer (answered, in a Send, read-only). */
  locked: boolean;
  offline: boolean;
  /** Nothing stages now (a Send in flight, or offline). */
  busy: boolean;
  onStage: () => void;
  onDrop: () => void;
}) {
  const at = timeText(prepared.at);
  const what = stagedAnswerText(card, prepared.choice);
  if (offline) {
    return (
      <section className="card-prepared" aria-label="Prepared answer" data-card-prepared="offline">
        <Icon name="clock" />
        <div className="card-staged-text">
          <span className="card-staged-label">
            Prepared on this device at {at}: it waits here until the Environment is back, and you
            stage it then
          </span>
          <p className="card-staged-words">{what}</p>
        </div>
        <Button size="sm" variant="ghost" onClick={onDrop} data-card-prepared-discard="">
          Discard
        </Button>
      </section>
    );
  }
  const fields = changedFields(prepared.snapshot, card);
  if (fields.length === 0 && !locked) {
    return (
      <section className="card-prepared" aria-label="Prepared answer" data-card-prepared="ready">
        <Icon name="clock" />
        <div className="card-staged-text">
          <span className="card-staged-label">
            Prepared on this device at {at} while offline: stage it for your next Send
          </span>
          <p className="card-staged-words">{what}</p>
        </div>
        <Button size="sm" disabled={busy} onClick={onStage} data-card-prepared-stage="">
          Stage it
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={busy}
          onClick={onDrop}
          data-card-prepared-discard=""
        >
          Discard
        </Button>
      </section>
    );
  }
  const choice = prepared.choice;
  const keepable =
    !locked &&
    (choice.kind === "option"
      ? card.options.some((o) => o.letter === choice.option)
      : choice.kind === "accept"
        ? card.recommendation !== null || card.resolution !== null
        : true);
  const was = prepared.snapshot;
  return (
    <fieldset
      className="changed-item"
      aria-label={`Card changed since you prepared this: ${what}`}
      data-card-prepared="changed"
    >
      <p className="changed-item-head">
        <Icon name="triangle-alert" />
        <strong>Card changed since you prepared this</strong>
        <span className="changed-item-label">{what}</span>
      </p>
      <p className="changed-item-what" data-changed-fields={fields.join(" ")}>
        {fields.length === 0
          ? "This Card no longer takes an answer: drop it."
          : `The room changed ${fieldsText(fields)}. `}
        {fields.length === 0
          ? null
          : keepable
            ? "Keep it (staged against the Card as it is now) or drop it."
            : "It no longer fits the Card: drop it."}
      </p>
      {fields.includes("options") || fields.includes("recommendation") ? (
        <dl className="changed-item-was">
          {fields.includes("options") ? (
            <>
              <dt>Options were</dt>
              <dd>
                {was.options.length === 0 ? (
                  <span className="changed-item-none">none</span>
                ) : (
                  <ul className="changed-item-options">
                    {was.options.map((o) => (
                      <li key={o.letter}>
                        <span className="card-option-letter mono">{o.letter}</span> {o.text}
                      </li>
                    ))}
                  </ul>
                )}
              </dd>
            </>
          ) : null}
          {fields.includes("recommendation") ? (
            <>
              <dt>Recommendation was</dt>
              <dd data-changed-was="recommendation">
                {was.recommendation === null ? (
                  <span className="changed-item-none">none</span>
                ) : (
                  was.recommendation.text
                )}
              </dd>
            </>
          ) : null}
        </dl>
      ) : null}
      <div className="changed-item-actions">
        {keepable ? (
          <Button
            size="sm"
            disabled={busy}
            title="Stage it against the Card as it is now"
            onClick={onStage}
            data-changed-keep=""
          >
            Keep
          </Button>
        ) : null}
        <Button
          size="sm"
          variant="warn"
          disabled={busy}
          title="Forget it on this device"
          onClick={onDrop}
          data-changed-drop=""
        >
          Drop
        </Button>
      </div>
    </fieldset>
  );
}

/** The recorded answer, in words, and where it came from. */
function RecordedAnswer({
  environment,
  effort,
  card,
  md,
}: {
  environment: EnvironmentId;
  effort: EffortId;
  card: CardModel;
  md: CardMd;
}) {
  const answer = card.answer;
  if (answer === null) return null;
  const choice = answer.choice;
  return (
    <div className="card-answer" data-card-answer={answer.via.kind}>
      <Icon name="circle-check" />
      <span className="card-answer-label">
        {answer.via.kind === "send"
          ? `Answered in Send #${answer.via.n}`
          : answer.via.kind === "wrap-up"
            ? `Answered by Wrap up in Send #${answer.via.n}`
            : "Answered"}
        {LABEL_JOIN}
      </span>
      {choice.kind === "text" && md.answerText !== null ? (
        <MdView
          tree={md.answerText}
          environment={environment}
          effort={effort}
          className="card-answer-text"
        />
      ) : choice.kind === "option" ? (
        <span>option {choice.option}</span>
      ) : card.resolution !== null ? (
        <span>accepted the resolution</span>
      ) : (
        <span>
          accepted the recommendation
          {card.recommendation?.option == null ? "" : ` (${card.recommendation.option})`}
        </span>
      )}
      {answer.via.kind === "conversation" ? <ViaConversationChip /> : null}
    </div>
  );
}

/** The pros/cons table a room fills when Bernardo asks it to explore a Card. */
function ExploreTable({
  environment,
  effort,
  card,
  md,
}: {
  environment: EnvironmentId;
  effort: EffortId;
  card: CardModel;
  md: CardMd;
}) {
  const explore = card.explore;
  if (explore === null) return null;
  return (
    <div className="card-explore">
      <table className="card-explore-table" aria-label="Pros and cons" data-card-explore-table="">
        <thead>
          <tr>
            <th scope="col">Option</th>
            <th scope="col">For</th>
            <th scope="col">Against</th>
          </tr>
        </thead>
        <tbody>
          {explore.rows.map((row, i) => {
            const trees = md.explore?.[i];
            return (
              // biome-ignore lint/suspicious/noArrayIndexKey: rows are positional; an option label may repeat
              <tr key={i}>
                <td className="card-explore-option">{row.option}</td>
                <td>
                  {trees === undefined ? null : (
                    <MdView tree={trees.pros} environment={environment} effort={effort} />
                  )}
                </td>
                <td>
                  {trees === undefined ? null : (
                    <MdView tree={trees.cons} environment={environment} effort={effort} />
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

/**
 * The Resolution card's own parts, read-only: the decision in one paragraph,
 * its ADR title or "no ADR, terms only", the terms it settles and, after
 * Wrap up, what the room assumed.
 */
function ResolutionFields({
  environment,
  effort,
  card,
  md,
}: {
  environment: EnvironmentId;
  effort: EffortId;
  card: CardModel;
  md: CardMd;
}) {
  const resolution = card.resolution;
  const trees = md.resolution;
  if (resolution === null || trees === null) return null;
  return (
    <section
      className="card-resolution"
      aria-label="The proposed resolution"
      data-card-resolution-fields=""
    >
      <MdView
        tree={trees.decision}
        environment={environment}
        effort={effort}
        className="card-resolution-decision"
      />
      <p className="card-resolution-adr" data-card-resolution-adr={resolution.adr.kind}>
        {resolution.adr.kind === "adr" ? (
          <Chip tone="done" wrap>
            ADR{JOIN}
            {resolution.adr.title}
          </Chip>
        ) : (
          <Chip tone="outline" wrap>
            no ADR, terms only
          </Chip>
        )}
      </p>
      {resolution.terms.length === 0 ? null : (
        <div className="card-resolution-part">
          <span className="card-part-label">Terms</span>
          <ul className="card-resolution-terms" aria-label="Terms">
            {resolution.terms.map((term, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: terms are positional and may repeat
              <li key={i}>
                <Chip wrap>{term}</Chip>
              </li>
            ))}
          </ul>
        </div>
      )}
      {trees.assumptions.length === 0 ? null : (
        <div className="card-resolution-part">
          <span className="card-part-label">What the room assumed</span>
          <ul aria-label="What the room assumed">
            {trees.assumptions.map((tree, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: assumptions are positional
              <li key={i}>
                <MdView tree={tree} environment={environment} effort={effort} />
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}

// ---------------------------------------------------------------------------
// "Card changed since you staged this"

const FIELD_WORDS: Readonly<Record<SnapshotField, string>> = {
  round: "the Round",
  title: "the title",
  body: "the body",
  options: "the options",
  recommendation: "the recommendation",
  status: "its status",
  resolution: "the resolution",
};

/** "the title", "the title and the options", "the title, the body and the options". */
function fieldsText(fields: readonly SnapshotField[]): string {
  const words = fields.map((f) => FIELD_WORDS[f]);
  return words.length <= 1
    ? (words[0] ?? "")
    : `${words.slice(0, -1).join(", ")} and ${words.at(-1)}`;
}

/** A changed flag, uniquely: `<card>:<item>` and a reply's index. */
export function flagKey(c: ChangedFlag): string {
  return c.index === null ? `${c.card}:${c.item}` : `${c.card}:${c.item}:${c.index}`;
}

export interface ChangedItemProps {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
  readonly item: ChangedFlag;
  /** The item as its chip names it ("4.1 · B", "reply on 4.1", "Wrap up · takes rec on …"). */
  readonly label: string;
  /** Keep is offered only while the Card can be restaged against. */
  readonly canKeep: boolean;
  readonly disabled: boolean;
  readonly onKeep: () => void;
  readonly onDrop: () => void;
  /** "Resolve k changed items ›" chose this item: bring it into view, focus it, then call `onAttended`. */
  readonly attention: boolean;
  readonly onAttended: () => void;
}

/**
 * An item staged on a Card that has since changed (ADR 0003, 0007): it names
 * the item and what changed, shows the Card as it was when staged, and offers
 * Keep (restage it against the Card now) or Drop. A Card the Record no longer
 * holds, or cannot read, offers Drop alone.
 */
export function ChangedItem({
  environment,
  effort,
  item,
  label,
  canKeep,
  disabled,
  onKeep,
  onDrop,
  attention,
  onAttended,
}: ChangedItemProps) {
  const ref = useRef<HTMLFieldSetElement>(null);
  useEffect(() => {
    if (!attention) return;
    ref.current?.scrollIntoView({ block: "center" });
    ref.current?.focus({ preventScroll: true });
    onAttended();
  }, [attention, onAttended]);

  const { was, fields } = item;
  return (
    <fieldset
      ref={ref}
      tabIndex={-1}
      className="changed-item"
      aria-label={`Card changed since you staged this: ${label}`}
      data-changed-item={flagKey(item)}
    >
      <p className="changed-item-head">
        <Icon name="triangle-alert" />
        <strong>Card changed since you staged this</strong>
        <span className="changed-item-label" data-changed-label="">
          {label}
        </span>
      </p>
      <p className="changed-item-what" data-changed-fields={fields.join(" ")}>
        The room changed {fieldsText(fields)}.{" "}
        {canKeep
          ? "Keep it (staged against the Card as it is now) or drop it before you Send."
          : "It no longer fits the Card: drop it before you Send."}
      </p>
      <dl className="changed-item-was">
        {fields.includes("title") ? (
          <>
            <dt>Title was</dt>
            <dd>
              <MdView tree={was.title} environment={environment} effort={effort} inline />
            </dd>
          </>
        ) : null}
        {fields.includes("body") ? (
          <>
            <dt>Body was</dt>
            <dd>
              {was.body.children.length === 0 ? (
                <span className="changed-item-none">empty</span>
              ) : (
                <MdView tree={was.body} environment={environment} effort={effort} />
              )}
            </dd>
          </>
        ) : null}
        {fields.includes("options") ? (
          <>
            <dt>Options were</dt>
            <dd>
              {was.options.length === 0 ? (
                <span className="changed-item-none">none</span>
              ) : (
                <ul className="changed-item-options">
                  {was.options.map((o) => (
                    <li key={o.letter}>
                      <span className="card-option-letter mono">{o.letter}</span>{" "}
                      <MdView tree={o.text} environment={environment} effort={effort} inline />
                    </li>
                  ))}
                </ul>
              )}
            </dd>
          </>
        ) : null}
        {fields.includes("recommendation") ? (
          <>
            <dt>Recommendation was</dt>
            <dd data-changed-was="recommendation">
              {was.recommendation === null ? (
                <span className="changed-item-none">none</span>
              ) : (
                <>
                  <MdView
                    tree={was.recommendation.text}
                    environment={environment}
                    effort={effort}
                    inline
                  />
                  <MdView
                    tree={was.recommendation.why}
                    environment={environment}
                    effort={effort}
                    className="changed-item-why"
                  />
                </>
              )}
            </dd>
          </>
        ) : null}
      </dl>
      <div className="changed-item-actions">
        {canKeep ? (
          <Button
            size="sm"
            disabled={disabled}
            title="Restage it against the Card as it is now"
            onClick={onKeep}
            data-changed-keep=""
          >
            Keep
          </Button>
        ) : null}
        <Button
          size="sm"
          variant="warn"
          disabled={disabled}
          title="Unstage it"
          onClick={onDrop}
          data-changed-drop=""
        >
          Drop
        </Button>
      </div>
    </fieldset>
  );
}
