// Main's live line (spec "Main's live line"; story 54; ADR 0033, 0036): one
// composed line under the Status band, so Bernardo knows why a room or a lane
// has not started:
//
//   main: in a turn 6m · 2 tickets waiting, oldest 12m · Sub-sessions 4 of 10
//
// It is composed from `words.ts` in the order `main_line_text` in
// `crates/schema/src/model.rs` composes it for `agent-flow show` (CHIP-15: a
// composed status line). Live only, and none while Main down or on a Finished
// effort: the model then carries no `mainLine`, and nothing is drawn. Ages
// are read on the serving daemon's clock (`model.at`).

import "./effort.css";
import type { EffortModel } from "../../generated/EffortModel";
import type { EpochMs } from "../../generated/EpochMs";
import type { MainLine } from "../../generated/MainLine";
import type { SubSessionCount } from "../../generated/SubSessionCount";
import {
  JOIN,
  LABEL_JOIN,
  LIVENESS_WORDS,
  MAIN_LINE,
  NOTHING_WAITING,
  OF,
  SPACE,
  SUB_SESSIONS,
  TICKET_WAITING,
  TICKETS_WAITING,
  TURN_UNKNOWN,
} from "../../generated/words";
import { Dot } from "../../ui/Dot";
import { ageText } from "../../ui/time";

/** `Sub-sessions 4 of 10`. */
export function subSessionsText(count: SubSessionCount): string {
  return `${SUB_SESSIONS}${SPACE}${count.open}${SPACE}${OF}${SPACE}${count.cap}`;
}

/** Main's line at `now`, as `main_line_text` composes it. */
export function mainLineText(line: MainLine, now: EpochMs): string {
  const age = (since: EpochMs): string => ageText(now - since);
  const turn =
    line.turn.state === "in-turn"
      ? `${LIVENESS_WORDS["in-turn"]}${SPACE}${age(line.turn.since)}`
      : line.turn.state === "idle"
        ? `${LIVENESS_WORDS.idle}${SPACE}${age(line.turn.since)}`
        : TURN_UNKNOWN;
  const waiting =
    line.waiting === null
      ? NOTHING_WAITING
      : `${line.waiting.count}${SPACE}${
          line.waiting.count === 1 ? TICKET_WAITING : TICKETS_WAITING
        }${SPACE}${age(line.waiting.oldestSince)}`;
  return `${MAIN_LINE}${LABEL_JOIN}${turn}${JOIN}${waiting}${JOIN}${subSessionsText(line.subSessions)}`;
}

export function LiveLine({ model }: { model: EffortModel }) {
  const line = model.live ? model.mainLine : null;
  if (line === null) return null;
  return (
    <p className="live-line" data-live-line="" data-turn={line.turn.state}>
      <Dot state={line.turn.state === "in-turn" ? "working" : "ready-to-start"} />
      <span className="live-line-text">{mainLineText(line, model.at)}</span>
    </p>
  );
}
