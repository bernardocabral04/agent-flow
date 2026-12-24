// A room's status as its Record says (ADR 0003), as a chip: waiting for
// Bernardo's Send (amber), working (blue) or resolved (teal). Nothing while
// the Record is broken. While a Send of his is outstanding (ADR 0046) it never
// waits on him: it says where the Send stands, in blue: `Send #3 queued`
// (logged, not delivered), `Send #3 · with the room` (delivered), or
// `working on Send #3` once delivered and the Record says working. A
// read-only room never handles its Send, so it shows none.

import type { RoomStatus } from "../generated/RoomStatus";
import {
  JOIN,
  SEND_FOOT_QUEUED,
  SEND_NUMBER,
  SPACE,
  WITH_THE_ROOM,
  WORKING_ON,
} from "../generated/words";
import { Chip, type ChipTone } from "./Chip";
import { Icon } from "./Icon";

const ROOM_STATUS_WORDS: Readonly<Record<RoomStatus, string>> = {
  waiting: "waiting",
  working: "working",
  resolved: "resolved",
};

const ROOM_STATUS_TONES: Readonly<Record<RoomStatus, ChipTone>> = {
  waiting: "waiting",
  working: "working",
  resolved: "done",
};

const ROOM_STATUS_MEANINGS: Readonly<Record<RoomStatus, string>> = {
  waiting: "Waiting for your Send",
  working: "Working on your last Send",
  resolved: "Resolved: its decision is recorded",
};

/** Where his outstanding Send stands, as the chip says it. */
export type RoomSendState = "queued" | "with-the-room" | "working";

const ROOM_SEND_MEANINGS: Readonly<Record<RoomSendState, string>> = {
  queued: "Your Send is logged: it goes to the room when the room can take it",
  "with-the-room": "The room has your Send and has not handled it yet",
  working: "The room is working on your Send",
};

/** His Send the room has not handled yet: its number, and when T3 accepted it (`null` while queued). */
export interface OutstandingRoomSend {
  readonly n: number;
  readonly delivered: number | null;
}

export function RoomStatusChip({
  status,
  send = null,
}: {
  readonly status: RoomStatus | null;
  readonly send?: OutstandingRoomSend | null;
}) {
  if (status === null) return null;
  if (send === null || status === "resolved") {
    return (
      <Chip
        tone={ROOM_STATUS_TONES[status]}
        title={ROOM_STATUS_MEANINGS[status]}
        data-room-status={status}
      >
        {ROOM_STATUS_WORDS[status]}
      </Chip>
    );
  }
  // Queued first: a Send logged while the room works on something else has
  // not reached it yet.
  const state: RoomSendState =
    send.delivered === null ? "queued" : status === "working" ? "working" : "with-the-room";
  const name = `${SEND_NUMBER}${send.n}`;
  const words =
    state === "working"
      ? `${WORKING_ON}${SPACE}${name}`
      : state === "queued"
        ? `${name}${SPACE}${SEND_FOOT_QUEUED}`
        : `${name}${JOIN}${WITH_THE_ROOM}`;
  return (
    <Chip
      tone="working"
      title={ROOM_SEND_MEANINGS[state]}
      data-room-status={status}
      data-room-send={state}
    >
      {state === "queued" ? <Icon name="clock" /> : null}
      {words}
    </Chip>
  );
}
