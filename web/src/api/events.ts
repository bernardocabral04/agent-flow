// One Environment's event stream (API-6; ADR 0034): the page's only
// `EventSource`. An `EventSource` cannot carry the proof's header, so each
// opening first asks `events-ticket` (a signed request, through the client)
// for a short-lived, single-use ticket, and opens `events` on it.
//
// The stream says `ready` first (and again when it fell behind: re-read what
// the page shows), then one `change` per topic that changed, then a
// `heartbeat` every 15 s. A stream that errs or falls silent is closed and
// opened again on a new ticket; the ticket is never kept (BST-4).
//
// A stream that broke may come back on another daemon (a Release, a
// rollback), which may speak another protocol. So the client is told when a
// stream breaks (`lost`), and a stream opened on any attempt after the first
// says `reopened` in place of its first `ready`: the client asks `hello` again
// before any view fetches (ticket 36).

import type { EventMessage } from "../generated/EventMessage";
import type { EventTopic } from "../generated/EventTopic";
import { EVENT_CHANGE, EVENT_HEARTBEAT, EVENT_READY } from "../generated/routes";
import type { EnvironmentClient } from "./client";

/** What a stream tells the page. */
export type StreamEvent = { kind: "ready" } | { kind: "change"; topic: EventTopic };

/**
 * What a stream tells its client: the page's events, `lost` when it broke, and
 * `reopened` for the first `ready` of one opened on any attempt after the first.
 */
export type StreamSignal = StreamEvent | { kind: "lost" } | { kind: "reopened" };

/** An open stream. */
export interface EventStream {
  close(): void;
}

/** Silence past this (three heartbeats missed, nearly) reopens the stream. */
const SILENCE_MS = 40_000;
/** The first wait before reopening after an error, and the longest. */
const REOPEN_FIRST_MS = 1_000;
const REOPEN_MAX_MS = 30_000;

/** Opens `client`'s stream, reopening it until closed; each signal goes to `onSignal`. */
export function openEvents(
  client: EnvironmentClient,
  onSignal: (signal: StreamSignal) => void,
): EventStream {
  let closed = false;
  /**
   * How many times it set out to open a stream. Every attempt after the first
   * is a reopening, a first that got no ticket included: time has passed
   * since the connection's `hello`.
   */
  let openings = 0;
  let source: EventSource | undefined;
  let silence: ReturnType<typeof setTimeout> | undefined;
  let reopen: ReturnType<typeof setTimeout> | undefined;
  let wait = REOPEN_FIRST_MS;

  const heard = (): void => {
    clearTimeout(silence);
    silence = setTimeout(restart, SILENCE_MS);
  };

  const shut = (): void => {
    clearTimeout(silence);
    source?.close();
    source = undefined;
  };

  function restart(): void {
    const broke = source !== undefined;
    shut();
    if (closed) return;
    if (broke) onSignal({ kind: "lost" });
    clearTimeout(reopen);
    reopen = setTimeout(() => void open(), wait);
    wait = Math.min(wait * 2, REOPEN_MAX_MS);
  }

  async function open(): Promise<void> {
    const again = openings++ > 0;
    let ticket: string;
    try {
      ticket = await client.eventsTicket();
    } catch {
      // Unreachable: the client is offline and opens a new stream when back.
      // Refused: the client acted on it (pair again, forbidden), or try later.
      if (client.connection.kind === "online") restart();
      return;
    }
    if (closed) return;
    const opened = new EventSource(client.eventsUrl(ticket));
    source = opened;
    heard();
    let ready = false;
    opened.addEventListener(EVENT_READY, () => {
      wait = REOPEN_FIRST_MS;
      heard();
      onSignal({ kind: again && !ready ? "reopened" : "ready" });
      ready = true;
    });
    opened.addEventListener(EVENT_CHANGE, (event) => {
      heard();
      const message = JSON.parse((event as MessageEvent<string>).data) as EventMessage;
      onSignal({ kind: "change", topic: message.topic });
    });
    opened.addEventListener(EVENT_HEARTBEAT, heard);
    // The browser would reconnect on the same, spent ticket: close and ask anew.
    opened.onerror = () => {
      if (source === opened) restart();
    };
  }

  void open();
  return {
    close() {
      closed = true;
      clearTimeout(reopen);
      shut();
    },
  };
}
