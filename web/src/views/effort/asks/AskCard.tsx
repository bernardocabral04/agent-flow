// One of main's asks with lettered options, expanded (ADR 0028, 0030, 0036):
// a Consent ask, an FYI, a hard stop (the round-3 Escalation and the ledger
// stop among them: their options and bodies are main's Card) and the PR.
//
// - The body, the options and the recommendation render through MdView
//   (ticket 77); an option's pictures sit under it in an ImageGallery, and a
//   click opens any of them full size through ImageViewer.
// - The last lettered option is the own-words text box: typed in place, it
//   grows with the text and, in use, takes the pending-action lime like any
//   chosen option (`data-chosen`).
// - "Send answer" is this ask's own, lime once an answer is chosen, and
//   reaches main at once through `ask-answer`. A Consent ask's allowing option
//   is sent instead by holding (HoldButton) through `ask-allow`; every other
//   answer sends on a tap.
// - While the Environment is offline every send is disabled (VW-4): the Card
//   offers "Prepare answer", kept on this device only (`prepareAnswer`,
//   BST-4), which Bernardo sends himself once the Environment is back; a
//   prepared consent still needs the hold. A tap while the client is asking
//   the Environment again waits for its answer, and says so; when it turns
//   out to be back, nothing is prepared: the choice stays, and Send is offered.
// - A PR has no options and no Send: its body links to GitHub, where it merges.

import { type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import type { Connection } from "../../../api/client";
import { prepareAnswer, useAction } from "../../../api/useAction";
import type { AskAnswer } from "../../../generated/AskAnswer";
import type { AskView } from "../../../generated/AskView";
import type { EffortId } from "../../../generated/EffortId";
import type { EnvironmentId } from "../../../generated/EnvironmentId";
import type { OptionLetter } from "../../../generated/OptionLetter";
import { HOLD_TO_ALLOW, LABEL_JOIN } from "../../../generated/words";
import { ImageGallery, imagesOf, MdView } from "../../../markdown/MdView";
import type { PreparedRow } from "../../../store/prepared";
import { Button } from "../../../ui/Button";
import { Icon } from "../../../ui/Icon";
import { timeText } from "../../../ui/time";
import { HoldButton } from "./HoldButton";

/**
 * How the hold works, after HOLD_TO_ALLOW: a literal this view alone shows
 * (CHIP-15), with no generated word.
 */
const HOLD_HINT = "press and hold for 1 s; letting go early cancels. Other answers send on a tap.";

/** What Bernardo chose on the Card: an option, or his own words. */
type Choice = { kind: "option"; option: OptionLetter } | { kind: "own" } | null;

/** The letter after the Card's last option: the own-words option's; none past Z. */
export function ownLetter(letters: readonly OptionLetter[]): string | null {
  const last = letters.at(-1);
  if (last === undefined) return "A";
  const next = last.charCodeAt(0) + 1;
  return next > "Z".charCodeAt(0) ? null : String.fromCharCode(next);
}

/** A prepared row's answer, as the Card's choice and words. */
function preparedChoice(row: PreparedRow | undefined): { choice: Choice; text: string } {
  if (row === undefined) return { choice: null, text: "" };
  const body = row.body as { option?: OptionLetter; answer?: AskAnswer };
  if (row.route === "ask-allow" && typeof body.option === "string") {
    return { choice: { kind: "option", option: body.option }, text: "" };
  }
  const answer = body.answer;
  if (answer?.kind === "option")
    return { choice: { kind: "option", option: answer.option }, text: "" };
  if (answer?.kind === "text") return { choice: { kind: "own" }, text: answer.text };
  return { choice: null, text: "" };
}

export interface AskCardProps {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
  readonly ask: AskView;
  /** Where the Environment stands. */
  readonly connection: Connection | null;
  /** It is Offline, a retry's `connecting` included. */
  readonly offline: boolean;
  /** The answer prepared for it on this device, if any. */
  readonly prepared: PreparedRow | undefined;
  /** The prepared answers changed (kept, sent or thrown away). */
  readonly onPreparedChange: () => void;
  /** Forgets the prepared answer of this ask. */
  readonly dropPrepared: () => Promise<void>;
  /** An answer is on its way: until `onSent`, its Card stays where it is, even once logged. */
  readonly onSending: () => void;
  /** An answer reached main. */
  readonly onSent: () => void;
  /**
   * The Environment refused an answer because the ask takes none here now
   * (answered on another device, or its effort Finished): it stops waiting.
   */
  readonly onClosed: () => void;
  /** It no longer waits on Bernardo (answered, or left open on a Finished effort): nothing to send. */
  readonly readOnly: boolean;
}

export function AskCard({
  environment,
  effort,
  ask,
  connection,
  offline,
  prepared,
  onPreparedChange,
  dropPrepared,
  onSending,
  onSent,
  onClosed,
  readOnly,
}: AskCardProps) {
  const card = ask.card;
  const md = ask.md;
  const answer = useAction(environment, "ask-answer");
  const allow = useAction(environment, "ask-allow");
  const initial = preparedChoice(prepared);
  const [choice, setChoice] = useState<Choice>(initial.choice);
  const [text, setText] = useState(initial.text);
  const [failure, setFailure] = useState<string | null>(null);
  // An answer is being prepared: up to a request's timeout while a retry's
  // `hello` is in flight. What is being kept does not change meanwhile.
  const [preparing, setPreparing] = useState(false);
  // The route the last send went by: its refusal is the one shown.
  const [tried, setTried] = useState<"answer" | "allow" | null>(null);
  // An answer reached main: nothing more is sent while the model catches up.
  const [done, setDone] = useState(false);
  const holdNote = useId();
  const textBox = useRef<HTMLTextAreaElement>(null);

  // A prepared answer read after the Card first drew (or prepared anew) is
  // taken as the choice; the same row read again changes nothing.
  const preparedKey = keyOf(prepared);
  const [seenPrepared, setSeenPrepared] = useState(preparedKey);
  if (preparedKey !== seenPrepared) {
    setSeenPrepared(preparedKey);
    if (prepared !== undefined) {
      const next = preparedChoice(prepared);
      setChoice(next.choice);
      setText(next.text);
    }
  }

  const last = tried === "allow" ? allow : tried === "answer" ? answer : null;
  // A 409 that says the ask takes no answer here ends the wait a refused
  // dispatch kept (`onSending`); a 503 (T3 did not take it) keeps the Send.
  const closedCode = last?.refusal?.code;
  // biome-ignore lint/correctness/useExhaustiveDependencies: only a new refusal ends the wait.
  useEffect(() => {
    if (closedCode === "ask-closed" || closedCode === "conflict") onClosed();
  }, [closedCode]);

  // The own-words box grows with its text.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `text` is what changes its height.
  useLayoutEffect(() => {
    const box = textBox.current;
    if (box === null) return;
    box.style.height = "auto";
    box.style.height = `${box.scrollHeight}px`;
  }, [text]);

  if (card === null || md === null) return null;
  const letters = card.options.map((o) => o.letter);
  const own = ownLetter(letters);
  const recommended = card.recommendation?.option ?? null;
  const consent = ask.kind === "consent" ? (card.consent ?? null) : null;
  const isPr = ask.kind === "pr";
  const online = connection?.kind === "online";
  const pending = answer.pending || allow.pending;
  const ownText = text.trim();
  const chosen: AskAnswer | null =
    choice?.kind === "option"
      ? { kind: "option", option: choice.option }
      : choice?.kind === "own" && ownText !== ""
        ? { kind: "text", text: ownText }
        : null;
  const holds = chosen?.kind === "option" && chosen.option === consent;
  const askParam = String(ask.ask);
  const params = { effort, ask: askParam };
  const notSent =
    last === null || last.pending
      ? null
      : last.refusal !== undefined
        ? `Not sent${LABEL_JOIN}${last.refusal.error}`
        : last.unreachable
          ? "Not sent: the Environment cannot be reached. Send it again once it is back."
          : null;
  const problem = failure ?? notSent;

  const sent = async (n: number | undefined): Promise<void> => {
    if (n === undefined) return;
    setDone(true);
    if (prepared !== undefined) {
      await dropPrepared();
      onPreparedChange();
    }
    onSent();
  };

  const send = async (): Promise<void> => {
    if (chosen === null || done) return;
    setFailure(null);
    onSending();
    if (holds && chosen.kind === "option") {
      setTried("allow");
      const got = await allow.send({ params, body: { option: chosen.option } });
      await sent(got?.n);
      return;
    }
    setTried("answer");
    const got = await answer.send({ params, body: { answer: chosen } });
    await sent(got?.n);
  };

  const prepare = async (): Promise<void> => {
    if (chosen === null) return;
    setFailure(null);
    setPreparing(true);
    try {
      const kept = holds
        ? await prepareAnswer(environment, "ask-allow", {
            effort,
            ask: askParam,
            body: { option: (chosen as { option: OptionLetter }).option },
          })
        : await prepareAnswer(environment, "ask-answer", {
            effort,
            ask: askParam,
            body: { answer: chosen },
          });
      setFailure(
        kept ? null : "Not prepared: the Environment is not offline now. Send it instead.",
      );
      onPreparedChange();
    } catch {
      setFailure("Not prepared: this browser did not keep it. Try again.");
    } finally {
      setPreparing(false);
    }
  };

  const discard = async (): Promise<void> => {
    await dropPrepared();
    onPreparedChange();
    setChoice(null);
    setText("");
  };

  const pick = (option: OptionLetter): void => setChoice({ kind: "option", option });

  let action: ReactNode = null;
  if (!isPr && !readOnly) {
    if (offline) {
      action = (
        <Button
          variant={chosen === null ? "default" : "primary"}
          disabled={chosen === null || preparing}
          aria-busy={preparing}
          onClick={() => void prepare()}
          data-ask-prepare=""
        >
          <Icon name="clock" />
          {preparing ? "Preparing…" : prepared === undefined ? "Prepare answer" : "Prepare again"}
        </Button>
      );
    } else if (holds) {
      action = (
        <HoldButton
          onHeld={() => void send()}
          disabled={!online || pending || done}
          describedBy={holdNote}
        />
      );
    } else {
      action = (
        <Button
          variant={chosen === null ? "default" : "primary"}
          disabled={chosen === null || !online || pending || done}
          aria-busy={pending}
          onClick={() => void send()}
          data-ask-send=""
          data-ready={chosen === null ? undefined : ""}
        >
          <Icon name="send" />
          Send answer
        </Button>
      );
    }
  }

  return (
    <div className="ask-card-body" data-ask-card="">
      <MdView tree={md.body} environment={environment} effort={effort} className="ask-prose" />
      {isPr ? null : (
        <fieldset className="ask-options">
          <legend className="visually-hidden">Options</legend>
          {md.options.map((o) => {
            const isChosen = choice?.kind === "option" && choice.option === o.letter;
            const images = imagesOf(o.text);
            return (
              <div className="ask-option-slot" key={o.letter}>
                <button
                  type="button"
                  className="ask-option"
                  aria-pressed={isChosen}
                  disabled={readOnly || preparing}
                  data-ask-option={o.letter}
                  data-chosen={isChosen ? "" : undefined}
                  onClick={() => pick(o.letter)}
                >
                  <span className="ask-option-letter mono">{o.letter}</span>
                  <span className="ask-option-body">
                    <MdView
                      tree={o.text}
                      environment={environment}
                      effort={effort}
                      inline
                      links={false}
                      className="ask-option-text"
                    />
                    {o.letter === consent || o.letter === recommended ? (
                      <span className="ask-option-tags">
                        {o.letter === consent ? (
                          <span className="ask-option-tag" data-ask-option-allows="">
                            <Icon name="hand" size="chip" />
                            {HOLD_TO_ALLOW}
                          </span>
                        ) : null}
                        {o.letter === recommended ? (
                          <span className="ask-option-tag" data-ask-option-recommended="">
                            recommended
                          </span>
                        ) : null}
                      </span>
                    ) : null}
                  </span>
                </button>
                <ImageGallery
                  images={images}
                  environment={environment}
                  effort={effort}
                  label={`Option ${o.letter}`}
                  className="ask-option-images"
                />
              </div>
            );
          })}
          {readOnly ? null : (
            <label
              className="ask-option ask-own"
              data-ask-own={own ?? ""}
              data-chosen={choice?.kind === "own" && ownText !== "" ? "" : undefined}
            >
              {own === null ? null : <span className="ask-option-letter mono">{own}</span>}
              <Icon name="pen-line" />
              <textarea
                ref={textBox}
                className="ask-own-text"
                rows={1}
                placeholder="Your own answer…"
                aria-label="Answer in your own words"
                value={text}
                disabled={preparing}
                onChange={(event) => {
                  setText(event.target.value);
                  setChoice(event.target.value.trim() === "" ? null : { kind: "own" });
                }}
                onFocus={() => {
                  if (text.trim() !== "") setChoice({ kind: "own" });
                }}
                data-ask-own-text=""
              />
            </label>
          )}
        </fieldset>
      )}
      {md.recommendation === null ? null : (
        <div className="ask-recommendation" data-ask-recommendation="">
          <MdView tree={md.recommendation.text} environment={environment} effort={effort} />
          <MdView
            tree={md.recommendation.why}
            environment={environment}
            effort={effort}
            className="ask-recommendation-why"
          />
        </div>
      )}
      {prepared === undefined ? null : (
        <p className="ask-note" data-ask-prepared="">
          <Icon name="clock" />
          <span>
            {readOnly
              ? `Prepared on this device at ${timeText(prepared.preparedAt)}, but this ask no longer waits on you: nothing is sent.`
              : offline
                ? `Prepared on this device at ${timeText(prepared.preparedAt)}: it waits here until you send it.`
                : `Prepared on this device at ${timeText(prepared.preparedAt)} while offline: send it now.`}
          </span>
          <Button
            size="sm"
            variant="ghost"
            disabled={preparing}
            onClick={() => void discard()}
            data-ask-prepared-discard=""
          >
            Discard
          </Button>
        </p>
      )}
      {problem === null ? null : (
        <p className="ask-note ask-note-error" role="alert" data-ask-refusal="">
          <Icon name="triangle-alert" />
          <span>{problem}</span>
        </p>
      )}
      {readOnly ? null : isPr ? (
        <p className="ask-note" data-ask-pr="">
          <Icon name="git-pull-request" />
          <span>Merge it on GitHub: the Board has no Send for a PR.</span>
        </p>
      ) : (
        <div className="ask-foot">
          {consent === null ? (
            <span className="ask-note">
              <Icon name="message-square" />
              <span>Or answer in main's conversation.</span>
            </span>
          ) : (
            <span className="ask-note" id={holdNote} data-ask-hold-note="">
              <Icon name="hand" />
              <span>
                {HOLD_TO_ALLOW}
                {LABEL_JOIN}
                {HOLD_HINT}
              </span>
            </span>
          )}
          {action}
        </div>
      )}
    </div>
  );
}

/** What makes a prepared row this row: its route, body and when it was prepared. */
function keyOf(row: PreparedRow | undefined): string {
  return row === undefined ? "" : JSON.stringify([row.route, row.preparedAt, row.body]);
}
