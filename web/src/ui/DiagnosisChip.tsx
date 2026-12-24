// The drill's diagnosis as a chip (ADR 0016, 0019; User Story 58): on a
// ticket's graph node (CHIP-4's shape), in its detail and on the phone's list.
// It draws the row the model serves (`DrillRowView`) and re-derives nothing:
//
// - Live (`since` set), it shows while the row asks main for an action
//   (`askingSince` set) or is `UNKNOWN`, as the diagnosis and how long it has
//   held (`STALLED 25m`), the age on `now`, the daemon's clock the view has.
// - Under the Scrubber (`recordedAt` set), the recorded diagnosis, with no age.
// - Otherwise (a ticket that is fine, starting or queued) none.
//
// Its tone is `error` for `UNKNOWN`, default otherwise: an ask of main is not
// one of Bernardo's (amber). Its title gives the reason and the action asked.
// A queued row's reason is QueuedChip's.

import type { DrillRowView } from "../generated/DrillRowView";
import type { EpochMs } from "../generated/EpochMs";
import { JOIN, LABEL_JOIN, MAIN_LINE, SPACE } from "../generated/words";
import { Chip } from "./Chip";
import { ageText } from "./time";

/** Whether the chip shows for this row. */
export function diagnosisShown(row: DrillRowView | null): row is DrillRowView {
  if (row === null) return false;
  if (row.recordedAt !== null) return true;
  return row.since !== null && (row.askingSince !== null || row.diagnosis === "UNKNOWN");
}

/** The chip's text: the diagnosis and its age live, the diagnosis alone when recorded. */
export function diagnosisText(row: DrillRowView, now: EpochMs): string {
  return row.since === null ? row.diagnosis : `${row.diagnosis}${SPACE}${ageText(now - row.since)}`;
}

export interface DiagnosisChipProps {
  /** The drill's row for the ticket, as the model serves it. */
  readonly row: DrillRowView | null;
  /** Now, on the daemon's clock. */
  readonly now: EpochMs;
  /** In a graph node: CHIP-4's shape. */
  readonly node?: boolean;
}

export function DiagnosisChip({ row, now, node = false }: DiagnosisChipProps) {
  if (!diagnosisShown(row)) return null;
  const text = diagnosisText(row, now);
  const title =
    row.action === null
      ? `${text}${LABEL_JOIN}${row.reason}`
      : `${text}${LABEL_JOIN}${row.reason}${JOIN}${MAIN_LINE}${LABEL_JOIN}${row.action}`;
  return (
    <Chip
      tone={row.diagnosis === "UNKNOWN" ? "error" : "default"}
      node={node}
      title={title}
      data-diagnosis={row.diagnosis}
    >
      {text}
    </Chip>
  );
}
