// An item that Requires attention, in words and as a link (ADR 0028, 0031): the
// one place where an item's one-line text and the path it opens are decided,
// for every view that draws an item: home's cards, the effort page's status
// band and the room's "you are here" strip.
//
// - An item opens where Bernardo acts on it: a room in its room, one of
//   main's asks on its effort page (`#ask-<n>`), anything else (a permission
//   prompt, an alarm) on its effort page, whose Banner or node carries "Open
//   in T3".
//
// Pure functions.

import type { AttentionItem } from "../generated/AttentionItem";
import type { EnvironmentId } from "../generated/EnvironmentId";
import {
  ASK_KIND_WORDS,
  BANNER_TITLES,
  JOIN,
  LABEL_JOIN,
  PERMISSION_PROMPT,
  PUSH_NOT_SENT,
} from "../generated/words";
import { pathOf } from "../router";

/** An item and its Environment: what a link to the item is built from. */
export interface ItemRef {
  readonly environment: EnvironmentId;
  readonly item: AttentionItem;
}

/** Where an item opens. */
export function itemPath({ environment, item }: ItemRef): string {
  const effort = pathOf({ view: "effort", environment, effort: item.effort });
  switch (item.subject.kind) {
    case "room":
      return pathOf({
        view: "room",
        environment,
        effort: item.effort,
        room: item.subject.room.room,
      });
    case "ask":
      return `${effort}#ask-${item.subject.ask}`;
    case "prompt":
    case "down":
    case "late":
      return effort;
  }
}

/** An alarm's title, with `push not sent: <why>` while its push did not go (PSH-6). */
function alarmText(title: string, why: string | null): string {
  return why === null ? title : `${title}${JOIN}${PUSH_NOT_SENT}${LABEL_JOIN}${why}`;
}

/** An item in one line: what waits, without its effort or age. */
export function itemText(item: AttentionItem): string {
  const subject = item.subject;
  switch (subject.kind) {
    case "room":
      return `Room ${subject.room.label}${JOIN}${subject.room.title}`;
    case "ask": {
      const kind = ASK_KIND_WORDS[subject.askKind];
      return subject.title === null
        ? `${kind}${JOIN}ask ${subject.ask}`
        : `${kind}${JOIN}ask ${subject.ask}${LABEL_JOIN}${subject.title}`;
    }
    case "prompt":
      return PERMISSION_PROMPT;
    case "down":
      return alarmText(BANNER_TITLES["main-down"], subject.alarm.pushNotSent);
    case "late":
      return alarmText(BANNER_TITLES["drill-late"], subject.alarm.pushNotSent);
  }
}
