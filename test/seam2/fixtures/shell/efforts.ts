// The effort model shell.spec.ts serves in place of the box daemon's own
// (ticket 70). Rooms need tickets 45 and 46 before the daemon's journals can
// put a ticket in the state the spec needs, so the spec lets the `effort`
// request reach the daemon, then serves this over its answer. Typed as the
// generated `EffortModel`, so a change to the model fails the typecheck here
// first. Ticket 80 swaps it for journal fixtures once those land.

import type { EffortModel } from "../../../../web/src/generated/EffortModel.ts";

/** Room 04's ticket in the common fixtures. */
export const ROOM_04_TICKET = "decision:04";

/** The box's `alpha` effort, as its daemon compiles it, with room 04's ticket waiting on Bernardo's Send. */
export function waitingOnRoom04(real: EffortModel): EffortModel {
  return {
    ...real,
    nodes: real.nodes.map((node) =>
      node.type === "ticket" && node.id === ROOM_04_TICKET
        ? {
            ...node,
            phase: "waiting",
            attention: true,
            needsYou: true,
            // as the daemon's node_state_text words it (CHIP-12)
            stateText: `${node.stateWord} · needs you`,
          }
        : node,
    ),
  };
}

/**
 * The box's `alpha` effort with Bernardo's Send #3 to room 04 outstanding
 * (ADR 0046, 0050), as the daemon compiles it (ticket 19): the node works,
 * its words `Send queued` until T3 accepts it, then `with the room`; the
 * room's Record says `working` once the room takes it up.
 */
export function sendTo04(delivered: number | null, status: "waiting" | "working") {
  return (real: EffortModel): EffortModel => ({
    ...real,
    rooms: real.rooms.map((room) =>
      room.ticket === ROOM_04_TICKET ? { ...room, status, outstanding: { n: 3, delivered } } : room,
    ),
    nodes: real.nodes.map((node) =>
      node.type === "ticket" && node.id === ROOM_04_TICKET
        ? {
            ...node,
            phase: "working",
            attention: false,
            needsYou: false,
            stateWord: delivered === null ? "Send queued" : "with the room",
            stateText: delivered === null ? "Send queued" : "with the room",
          }
        : node,
    ),
  });
}
