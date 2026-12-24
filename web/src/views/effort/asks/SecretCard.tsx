// A Secret Card (ADR 0028, 0030; BST-4): a masked field with a show toggle,
// a note on where the value goes, and its own "Send secret", which sends the
// value alone and at once through `secret` (or `secret-replace` for a new
// value). The value is never staged, never prepared and never kept by the
// page: the field is uncontrolled, so the value sits only in the input until
// it is sent, and the input is emptied and gone once it is. After that the
// Card names only where the value is kept, then "deleted" and when once main
// took it, each with Replace. The field is a text field masked by CSS, never a
// password field: a browser offers to save a password field's value in its
// password manager once the field goes away after a send.
//
// While the Environment is offline the field is disabled: a secret waits for
// no one on this device. A closed ask, or any ask of a Finished or Abandoned
// effort, takes nothing: no field, no Replace (the daemon would refuse it).

import { useRef, useState } from "react";
import type { Connection } from "../../../api/client";
import { useAction } from "../../../api/useAction";
import type { AskView } from "../../../generated/AskView";
import type { EffortId } from "../../../generated/EffortId";
import type { EnvironmentId } from "../../../generated/EnvironmentId";
import { LABEL_JOIN } from "../../../generated/words";
import { MdView } from "../../../markdown/MdView";
import { Button } from "../../../ui/Button";
import { Icon } from "../../../ui/Icon";
import { timeText } from "../../../ui/time";

export interface SecretCardProps {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
  readonly ask: AskView;
  readonly connection: Connection | null;
  /** It is Offline, a retry's `connecting` included. */
  readonly offline: boolean;
  /** The effort is Finished or Abandoned. */
  readonly ended: boolean;
  /** A value reached its file. */
  readonly onSent: () => void;
}

export function SecretCard({
  environment,
  effort,
  ask,
  connection,
  offline,
  ended,
  onSent,
}: SecretCardProps) {
  const first = useAction(environment, "secret");
  const replace = useAction(environment, "secret-replace");
  const field = useRef<HTMLInputElement>(null);
  const [typed, setTyped] = useState(false);
  const [shown, setShown] = useState(false);
  const [replacing, setReplacing] = useState(false);
  const [tried, setTried] = useState(false);

  const state = ask.secret ?? { kind: "empty" };
  const online = connection?.kind === "online";
  // Only an open ask of an effort still under way takes a value.
  const takes = ask.status.kind === "open" && !ask.leftOpen && !ended;
  const asking = takes && (state.kind === "empty" || replacing);
  const action = state.kind === "empty" ? first : replace;
  const pending = action.pending;

  const clear = (): void => {
    if (field.current !== null) field.current.value = "";
    setTyped(false);
    setShown(false);
  };

  const send = async (): Promise<void> => {
    const input = field.current;
    if (input === null || input.value === "") return;
    setTried(true);
    const got = await action.send({
      params: { effort, ask: String(ask.ask) },
      body: { value: input.value },
    });
    if (got === undefined) return;
    clear();
    setReplacing(false);
    setTried(false);
    onSent();
  };

  const problem =
    !tried || pending
      ? null
      : action.refusal !== undefined
        ? `Not sent${LABEL_JOIN}${action.refusal.error}`
        : action.unreachable
          ? "Not sent: the Environment cannot be reached."
          : null;

  return (
    <div className="ask-card-body" data-ask-card="" data-secret-state={state.kind}>
      {ask.md === null ? null : (
        <MdView
          tree={ask.md.body}
          environment={environment}
          effort={effort}
          className="ask-prose"
        />
      )}
      {asking ? (
        <>
          <div className="ask-secret-field">
            <Icon name="lock" />
            <input
              ref={field}
              type="text"
              className={shown ? "ask-secret-input" : "ask-secret-input ask-secret-masked"}
              autoComplete="off"
              autoCapitalize="off"
              autoCorrect="off"
              spellCheck={false}
              placeholder="Paste or type the value"
              aria-label="The secret's value"
              disabled={!online || pending}
              data-masked={shown ? undefined : ""}
              data-1p-ignore=""
              data-lpignore="true"
              data-bwignore=""
              data-form-type="other"
              onInput={(event) => setTyped(event.currentTarget.value !== "")}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  void send();
                }
              }}
              data-secret-field=""
            />
            <Button
              size="sm"
              variant="ghost"
              pressed={shown}
              onClick={() => setShown((s) => !s)}
              aria-label="Show the value"
              data-secret-show=""
            >
              <Icon name={shown ? "eye-off" : "eye"} />
            </Button>
          </div>
          <p className="ask-note" data-secret-note="">
            <Icon name="lock" />
            <span>
              Kept in a file only you can read, never in the ask log, never shown again. Only on the
              Board: never type it into a conversation.
            </span>
          </p>
          {offline ? (
            <p className="ask-note" data-secret-offline="">
              <Icon name="wifi-off" />
              <span>
                A secret is never kept on this device: send it once the Environment is back.
              </span>
            </p>
          ) : null}
          {problem === null ? null : (
            <p className="ask-note ask-note-error" role="alert" data-ask-refusal="">
              <Icon name="triangle-alert" />
              <span>{problem}</span>
            </p>
          )}
          <div className="ask-foot">
            {replacing ? (
              <Button
                variant="ghost"
                onClick={() => {
                  clear();
                  setReplacing(false);
                }}
                data-secret-cancel=""
              >
                Cancel
              </Button>
            ) : (
              <span />
            )}
            <Button
              variant={typed ? "primary" : "default"}
              disabled={!typed || !online || pending}
              aria-busy={pending}
              onClick={() => void send()}
              data-secret-send=""
            >
              <Icon name="send" />
              Send secret
            </Button>
          </div>
        </>
      ) : (
        <div className="ask-foot">
          {state.kind === "stored" ? (
            <span className="ask-note" data-secret-stored="">
              <Icon name="circle-check" />
              <span>
                Kept since {timeText(state.at)}. Main was told where:{" "}
                <span className="mono">{state.path}</span>
              </span>
            </span>
          ) : state.kind === "deleted" ? (
            <span className="ask-note" data-secret-deleted="">
              <Icon name="trash-2" />
              <span>Deleted {timeText(state.at)}, once main took it.</span>
            </span>
          ) : null}
          {takes ? (
            <Button
              size="sm"
              disabled={!online}
              onClick={() => setReplacing(true)}
              data-secret-replace=""
            >
              <Icon name="refresh-cw" />
              Replace
            </Button>
          ) : null}
        </div>
      )}
    </div>
  );
}
