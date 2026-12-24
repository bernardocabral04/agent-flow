// The room's header (ADR 0007, 0028; spec "The room"; User Story 20): what
// Bernardo is talking to. The room's number and its ticket's title, its
// status as its Record says, how the T3 reach reads its thread now, its type,
// its Environment (ADR 0031), its provider's logo and model (a Sub-session:
// the speech bubble; the logo says where it runs, ADR 0028), and "Open in T3":
// its thread in T3 (`OpenInT3`), where he can answer too (an answer typed
// there shows on the Card as "via conversation"). Every fact is a component chip
// (CHIP-14); "Open in T3" shows only when the
// daemon serves the link (live, and T3 named its Environment).
//
// While a Send of his is outstanding the status chip says where it stands, in
// blue, never waiting on him (ADR 0046).
//
// A room whose Record is broken still has its header: its number, its title
// and whatever the room view knows without the Record.

import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { RoomView } from "../../generated/RoomView";
import { AgentModelMark } from "../../ui/AgentModelMark";
import { EnvironmentChip } from "../../ui/EnvironmentChip";
import { LivenessChip } from "../../ui/LivenessChip";
import { OpenInT3 } from "../../ui/OpenInT3";
import { RoomStatusChip } from "../../ui/RoomStatusChip";
import { RoomTypeChip } from "../../ui/RoomTypeChip";

export interface RoomHeaderProps {
  readonly environment: EnvironmentId;
  /** The room, live or its last known state. */
  readonly view: RoomView;
}

export function RoomHeader({ environment, view }: RoomHeaderProps) {
  const record = view.record;
  // A read-only room never handles its Send: its chip says its Record's status.
  const outstanding =
    view.readOnly === null ? (view.sends.sends.find((s) => s.outstanding) ?? null) : null;
  return (
    <header className="room-header" data-room-header="" data-environment={environment}>
      <h1 className="room-header-title">
        <span className="room-header-label" data-room-label="">
          {view.label}
        </span>
        <span className="room-header-name" data-room-title="">
          {view.title}
        </span>
      </h1>
      <span className="room-header-facts">
        <RoomStatusChip
          status={record?.status ?? null}
          send={
            outstanding === null ? null : { n: outstanding.n, delivered: outstanding.delivered }
          }
        />
        <LivenessChip liveness={view.liveness} />
        <RoomTypeChip type={record?.type ?? null} />
        <EnvironmentChip environment={environment} />
        {record?.agent == null ? null : <AgentModelMark agent={record.agent} subSession />}
      </span>
      <OpenInT3
        link={view.t3}
        thread="the room's thread"
        note="what you type there reaches the room too"
        className="btn btn-default btn-sm room-header-t3"
        data-room-t3=""
      />
    </header>
  );
}
