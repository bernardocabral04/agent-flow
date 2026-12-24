// A room's staged items (ADR 0003, 0007): what Bernardo has staged and not
// yet sent, following him between the Mac and the phone. Ported from
// matt-board's `web/src/views/room/useStaged.ts`.
//
// - The daemon holds one staged set per room (the `staged` route). Every edit
//   replaces the whole set with the one this page shows plus the edit (the
//   last edit wins; the other device hears it on the event stream's `staged`
//   topic and fetches the room again).
// - An edit shows at once. Writes go one at a time: edits made while one is in
//   flight collapse into one more write after it, so the set the daemon ends
//   with is always the newest one shown here. A refused write drops back to
//   the daemon's set and says why, beside the Card it came from when it came
//   from one (a credential-looking answer, ADR 0005).
// - Each item keeps a snapshot of its Card as staged (`snapshotOf`); the
//   daemon flags an item whose Card has since changed (`changed`). Keep
//   restages it against the Card now (`restage`); Drop removes it
//   (`dropChanged`). While an edit is not yet written, the flags shown are the
//   daemon's last ones still true of the set shown (`stillChanged`), so Keep
//   and Drop clear at once.
// - Send carries the Send number and the revision of the set he sees: the
//   drawn one, or his own edit as soon as it is stored. So Bernardo sends
//   exactly what he sees: a set another device changed since is refused, not
//   sent. The route answers once the Send is logged, `queued` when the room
//   cannot take it now; its delivery follows on the event stream.
// - While the Environment is not online nothing stages and nothing is sent
//   (VW-4): the room shows its last known state.
//
// The pure edits below build the next set; `useStaged` writes it.

import { useCallback, useRef, useState } from "react";
import { clientOf, Refused, Unreachable } from "../../api/client";
import type { Model } from "../../api/useModel";
import type { AnswerChoice } from "../../generated/AnswerChoice";
import type { Card } from "../../generated/Card";
import type { CardId } from "../../generated/CardId";
import type { CardSnapshot } from "../../generated/CardSnapshot";
import type { CardView } from "../../generated/CardView";
import type { ChangedItem } from "../../generated/ChangedItem";
import type { EffortId } from "../../generated/EffortId";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { RoomView } from "../../generated/RoomView";
import type { SnapshotField } from "../../generated/SnapshotField";
import type { StagedCard } from "../../generated/StagedCard";
import type { StagedItems } from "../../generated/StagedItems";
import type { StagedSet } from "../../generated/StagedSet";
import type { StagedWrap } from "../../generated/StagedWrap";
import { JOIN, LABEL_JOIN } from "../../generated/words";

// ---------------------------------------------------------------------------
// Cards

/** The Cards of a room view, readable or broken; none before its Record folds. */
export function cardsOf(view: RoomView | undefined): readonly CardView[] {
  return view?.record?.cards ?? [];
}

/** A readable Card of `cards`. */
export function cardOf(cards: readonly CardView[], id: string): Card | undefined {
  for (const c of cards) if (c.kind === "card" && c.card.id === id) return c.card;
  return undefined;
}

/** A Card view's id: the Card's, or the broken Card's id as written. */
export function viewId(view: CardView): string {
  return view.kind === "card" ? view.card.id : view.id;
}

/** How a chip names a Card: its id, or "Resolution" for the Resolution card. */
export function cardName(id: string, cards: readonly CardView[]): string {
  return cardOf(cards, id)?.resolution != null ? "Resolution" : id;
}

/** The Card as an item is staged against: the fields "Card changed" compares. */
export function snapshotOf(card: Card): CardSnapshot {
  return {
    round: card.round,
    title: card.title,
    body: card.body,
    options: card.options,
    recommendation: card.recommendation,
    status: card.status,
    resolution: card.resolution,
  };
}

/** Whether two JSON values are the same, key order aside. */
function same(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const x = a as Record<string, unknown>;
  const y = b as Record<string, unknown>;
  const keys = Object.keys(x);
  if (keys.length !== Object.keys(y).length) return false;
  return keys.every((key) => key in y && same(x[key], y[key]));
}

/** The fields of `card` that differ from `snapshot`, as the daemon compares them. */
/** Every field a snapshot holds, in the daemon's order: a new field fails the typecheck until listed. */
const SNAPSHOT_FIELDS: Readonly<Record<SnapshotField, number>> = {
  round: 0,
  title: 1,
  body: 2,
  options: 3,
  recommendation: 4,
  status: 5,
  resolution: 6,
};

/**
 * The fields of `card` that differ from `snapshot`, as the daemon compares
 * them (`changed_fields` in `crates/compiler/src/staged.rs`). The page uses it
 * only to clear a flag at once while an edit is not yet written
 * (`stillChanged`); the daemon's flags on the next answer are the authority.
 */
export function changedFields(snapshot: CardSnapshot, card: Card): SnapshotField[] {
  const now = snapshotOf(card);
  return (Object.keys(SNAPSHOT_FIELDS) as SnapshotField[])
    .sort((a, b) => SNAPSHOT_FIELDS[a] - SNAPSHOT_FIELDS[b])
    .filter((field) => !same(snapshot[field], now[field]));
}

// ---------------------------------------------------------------------------
// Naming staged items

/** One staged item, as a chip names it and an edit removes or keeps it. */
export type StagedRef =
  | { readonly kind: "answer" | "defer" | "explore" | "reopen"; readonly card: CardId }
  | { readonly kind: "reply"; readonly card: CardId; readonly index: number }
  | { readonly kind: "proto"; readonly index: number }
  | { readonly kind: "wrap" };

/** One staged item as the dock shows it. */
export interface StagedChip {
  /** Stable within one set. */
  readonly key: string;
  /** "4.5 · B", "defer 4.5", "Wrap up · takes rec on 4.3, 4.4". */
  readonly label: string;
  readonly ref: StagedRef;
  /** Its Card changed since it was staged. */
  readonly changed: boolean;
}

const EMPTY_CARD: StagedCard = {
  answer: null,
  defer: null,
  explore: null,
  reopen: null,
  replies: [],
};

/** The empty set's items. */
export const EMPTY_ITEMS: StagedItems = { cards: {}, proto: [], wrap: null };

function trunc(text: string, max: number): string {
  const one = text.replace(/\s+/g, " ").trim();
  return one.length <= max ? one : `${one.slice(0, max - 1)}…`;
}

/** The staged Card ids in the Record's Card order, then any it does not hold, sorted. */
function inCardOrder(ids: readonly string[], cards: readonly CardView[]): string[] {
  const order = new Map(cards.map((c, i) => [viewId(c), i]));
  return [...ids].sort((a, b) => {
    const x = order.get(a) ?? Number.POSITIVE_INFINITY;
    const y = order.get(b) ?? Number.POSITIVE_INFINITY;
    return x === y ? (a < b ? -1 : a > b ? 1 : 0) : x - y;
  });
}

/** What a staged answer says: the option it picks, the recommendation's option, or the words. */
export function answerText(choice: AnswerChoice, recommended: string | null): string {
  if (choice.kind === "accept") return recommended ?? "accept";
  if (choice.kind === "option") return choice.option;
  return `“${trunc(choice.text, 24)}”`;
}

/** The key of the chip a changed flag's item shows as (Wrap up is one chip for every Card it takes). */
export function chipKeyOf(c: ChangedItem): string {
  if (c.item === "wrap") return "wrap";
  return c.item === "reply" ? `${c.card}:reply:${c.index ?? 0}` : `${c.card}:${c.item}`;
}

/** Every staged item, in the order a Send carries them: per Card in Card order, then Wrap up, then Prototype notes. */
export function stagedChips(
  items: StagedItems,
  cards: readonly CardView[],
  changed: readonly ChangedItem[],
): StagedChip[] {
  const flagged = (card: string, item: ChangedItem["item"], index: number | null = null) =>
    changed.some(
      (c) => c.card === card && c.item === item && (item !== "reply" || c.index === index),
    );
  const out: StagedChip[] = [];
  for (const id of inCardOrder(Object.keys(items.cards), cards)) {
    const c = items.cards[id];
    if (c === undefined) continue;
    const name = cardName(id, cards);
    if (c.answer !== null) {
      out.push({
        key: `${id}:answer`,
        label: `${name}${JOIN}${answerText(c.answer.choice, c.answer.snapshot.recommendation?.option ?? null)}`,
        ref: { kind: "answer", card: id },
        changed: flagged(id, "answer"),
      });
    }
    c.replies.forEach((_reply, index) => {
      out.push({
        key: `${id}:reply:${index}`,
        label: `reply on ${name}`,
        ref: { kind: "reply", card: id, index },
        changed: flagged(id, "reply", index),
      });
    });
    for (const kind of ["defer", "reopen", "explore"] as const) {
      if (c[kind] !== null) {
        out.push({
          key: `${id}:${kind}`,
          label: `${kind} ${name}`,
          ref: { kind, card: id },
          changed: flagged(id, kind),
        });
      }
    }
  }
  if (items.wrap !== null) {
    const ids = inCardOrder(Object.keys(items.wrap.cards), cards);
    out.push({
      key: "wrap",
      label: `Wrap up${JOIN}takes rec on ${ids.join(", ")}`,
      ref: { kind: "wrap" },
      changed: changed.some((c) => c.item === "wrap"),
    });
  }
  items.proto.forEach((_text, index) => {
    out.push({
      key: `proto:${index}`,
      label: "prototype note",
      ref: { kind: "proto", index },
      changed: false,
    });
  });
  return out;
}

/** How many items a Send of `items` carries (each Card's items, Wrap up, each Prototype note). */
export function stagedCount(items: StagedItems): number {
  let n = items.proto.length + (items.wrap === null ? 0 : 1);
  for (const c of Object.values(items.cards)) {
    if (c === undefined) continue;
    n += c.replies.length;
    for (const kind of ["answer", "defer", "explore", "reopen"] as const) {
      if (c[kind] !== null) n += 1;
    }
  }
  return n;
}

// ---------------------------------------------------------------------------
// Edits: each returns the next set, never changing the one it is given

const isEmptyCard = (c: StagedCard): boolean =>
  c.answer === null &&
  c.defer === null &&
  c.explore === null &&
  c.reopen === null &&
  c.replies.length === 0;

function withCard(items: StagedItems, id: CardId, next: StagedCard): StagedItems {
  const cards = { ...items.cards };
  if (isEmptyCard(next)) delete cards[id];
  else cards[id] = next;
  return { ...items, cards };
}

/** Wrap up without `id` (an answer staged on a Card takes it out of Wrap up); null once it covers nothing. */
function withoutWrapCard(wrap: StagedWrap | null, id: CardId): StagedWrap | null {
  if (wrap === null || wrap.cards[id] === undefined) return wrap;
  const cards = { ...wrap.cards };
  delete cards[id];
  return Object.keys(cards).length === 0 ? null : { cards };
}

/** Stage an answer on a Card (accept, an option, or his words); it replaces a staged defer. */
export function stageAnswer(items: StagedItems, card: Card, choice: AnswerChoice): StagedItems {
  const current = items.cards[card.id] ?? EMPTY_CARD;
  const next = withCard(items, card.id, {
    ...current,
    defer: null,
    answer: { choice, snapshot: snapshotOf(card) },
  });
  return { ...next, wrap: withoutWrapCard(next.wrap, card.id) };
}

/** Stage or unstage defer, explore or reopen on a Card. Deferring replaces a staged answer and leaves Wrap up. */
export function toggleFlag(
  items: StagedItems,
  card: Card,
  flag: "defer" | "explore" | "reopen",
): StagedItems {
  const current = items.cards[card.id] ?? EMPTY_CARD;
  if (current[flag] !== null) return withCard(items, card.id, { ...current, [flag]: null });
  const staged = { snapshot: snapshotOf(card) };
  if (flag !== "defer") return withCard(items, card.id, { ...current, [flag]: staged });
  const next = withCard(items, card.id, { ...current, answer: null, defer: staged });
  return { ...next, wrap: withoutWrapCard(next.wrap, card.id) };
}

/** Stage a thread message on a Card (the thread panel's, ticket 76). */
export function stageReply(items: StagedItems, card: Card, text: string): StagedItems {
  const c = items.cards[card.id] ?? EMPTY_CARD;
  return withCard(items, card.id, {
    ...c,
    replies: [...c.replies, { text, snapshot: snapshotOf(card) }],
  });
}

/** Stage a note on the Prototype's feedback thread (it goes out as `prototype-feedback`; ticket 76). */
export function stageProto(items: StagedItems, text: string): StagedItems {
  return { ...items, proto: [...items.proto, text] };
}

/** The Cards a Send the room has not handled yet carried: locked until it does. */
export function sentCards(view: RoomView): Set<CardId> {
  return new Set(view.sends.sends.flatMap((s) => (s.outstanding ? s.cards : [])));
}

/**
 * The Cards Wrap up would take the recommendation on: every open Card with
 * one, no staged answer or defer, and not in a Send the room has not handled
 * yet.
 */
export function wrapTargets(
  items: StagedItems,
  cards: readonly CardView[],
  sent: ReadonlySet<CardId> = new Set(),
): Card[] {
  return cards.flatMap((view) => {
    if (view.kind !== "card") return [];
    const c = view.card;
    const staged = items.cards[c.id];
    const takes =
      (c.status === "open" || c.status === "reopened") &&
      c.resolution === null &&
      c.recommendation !== null &&
      (staged?.answer ?? null) === null &&
      (staged?.defer ?? null) === null &&
      !sent.has(c.id);
    return takes ? [c] : [];
  });
}

/** Stage Wrap up (one recommendation per open Card), or unstage it. */
export function toggleWrap(
  items: StagedItems,
  cards: readonly CardView[],
  sent: ReadonlySet<CardId> = new Set(),
): StagedItems {
  if (items.wrap !== null) return { ...items, wrap: null };
  const targets = wrapTargets(items, cards, sent);
  if (targets.length === 0) return items;
  return {
    ...items,
    wrap: { cards: Object.fromEntries(targets.map((c) => [c.id, snapshotOf(c)])) },
  };
}

/** Remove one staged item. */
export function unstage(items: StagedItems, ref: StagedRef): StagedItems {
  switch (ref.kind) {
    case "wrap":
      return { ...items, wrap: null };
    case "proto":
      return { ...items, proto: items.proto.filter((_t, i) => i !== ref.index) };
    case "reply": {
      const c = items.cards[ref.card] ?? EMPTY_CARD;
      return withCard(items, ref.card, {
        ...c,
        replies: c.replies.filter((_r, i) => i !== ref.index),
      });
    }
    default: {
      const c = items.cards[ref.card] ?? EMPTY_CARD;
      return withCard(items, ref.card, { ...c, [ref.kind]: null });
    }
  }
}

/** Keep an item whose Card changed: restage it against the Card now. */
export function restage(items: StagedItems, ref: StagedRef, card: Card): StagedItems {
  const snapshot = snapshotOf(card);
  switch (ref.kind) {
    case "proto":
      return items;
    case "wrap":
      return items.wrap === null || items.wrap.cards[card.id] === undefined
        ? items
        : { ...items, wrap: { cards: { ...items.wrap.cards, [card.id]: snapshot } } };
    case "reply": {
      const c = items.cards[ref.card] ?? EMPTY_CARD;
      return withCard(items, ref.card, {
        ...c,
        replies: c.replies.map((r, i) => (i === ref.index ? { ...r, snapshot } : r)),
      });
    }
    case "answer": {
      const c = items.cards[ref.card] ?? EMPTY_CARD;
      return c.answer === null
        ? items
        : withCard(items, ref.card, { ...c, answer: { ...c.answer, snapshot } });
    }
    default: {
      const c = items.cards[ref.card] ?? EMPTY_CARD;
      return c[ref.kind] === null
        ? items
        : withCard(items, ref.card, { ...c, [ref.kind]: { snapshot } });
    }
  }
}

/** The staged item a changed flag names. */
export function changedRef(c: ChangedItem): StagedRef {
  if (c.item === "wrap") return { kind: "wrap" };
  if (c.item === "reply") return { kind: "reply", card: c.card, index: c.index ?? 0 };
  return { kind: c.item, card: c.card };
}

/** Drop an item whose Card changed. Wrap up drops only that Card (and goes once it covers none). */
export function dropChanged(items: StagedItems, c: ChangedItem): StagedItems {
  return c.item === "wrap"
    ? { ...items, wrap: withoutWrapCard(items.wrap, c.card) }
    : unstage(items, changedRef(c));
}

/** The snapshot `items` holds for the item a changed flag names (a reply at `index`); undefined once it is gone. */
function snapshotIn(
  items: StagedItems,
  c: ChangedItem,
  index: number | null = c.index,
): CardSnapshot | undefined {
  if (c.item === "wrap") return items.wrap?.cards[c.card];
  const staged = items.cards[c.card];
  if (c.item === "reply") return staged?.replies[index ?? 0]?.snapshot;
  return staged?.[c.item]?.snapshot;
}

/**
 * The daemon's changed flags (for the set it confirmed, `from`) still true
 * of `items`, the set shown: the item is still staged and its snapshot still
 * differs from the Card now (a Card the Record no longer holds, or cannot
 * read, stays changed). A reply is followed to where it now stands (removing
 * an earlier reply moves it up): the same staged reply, else the first
 * unclaimed one with its text.
 */
export function stillChanged(
  changed: readonly ChangedItem[],
  from: StagedItems,
  items: StagedItems,
  cards: readonly CardView[],
): ChangedItem[] {
  const differs = (snapshot: CardSnapshot, id: string): boolean => {
    const card = cardOf(cards, id);
    return card === undefined || changedFields(snapshot, card).length > 0;
  };
  const claimed = new Set<string>();
  return changed.flatMap((c): ChangedItem[] => {
    if (c.item !== "reply") {
      const snapshot = snapshotIn(items, c);
      return snapshot !== undefined && differs(snapshot, c.card) ? [c] : [];
    }
    const was = from.cards[c.card]?.replies[c.index ?? 0];
    const now = items.cards[c.card]?.replies ?? [];
    const free = (r: (typeof now)[number], i: number): boolean =>
      !claimed.has(`${c.card}:${i}`) && differs(r.snapshot, c.card);
    let at = was === undefined ? -1 : now.findIndex((r, i) => r === was && free(r, i));
    if (at < 0 && was !== undefined) {
      at = now.findIndex((r, i) => r.text === was.text && free(r, i));
    }
    if (at < 0) return [];
    claimed.add(`${c.card}:${at}`);
    return [{ ...c, index: at }];
  });
}

/**
 * Whether keeping a changed item would stand against the Card now (the
 * daemon's rules for a staged set): an option answer needs its option still
 * offered, and accepting, like Wrap up, needs a recommendation to take
 * (accepting the Resolution card accepts the resolution itself).
 */
export function canKeep(items: StagedItems, c: ChangedItem, card: Card): boolean {
  if (c.item === "wrap") return card.recommendation !== null;
  if (c.item !== "answer") return true;
  const choice = items.cards[c.card]?.answer?.choice;
  if (choice?.kind === "option") return card.options.some((o) => o.letter === choice.option);
  if (choice?.kind === "accept") return card.recommendation !== null || card.resolution !== null;
  return true;
}

// ---------------------------------------------------------------------------
// The hook

/** A refusal, said where Bernardo acts next. */
export interface StagedError {
  /** One line. */
  readonly line: string;
  /** The Card whose edit was refused, to say it there; null for a Send or a dock edit. */
  readonly card: CardId | null;
}

export interface Staged {
  /** The items to show: the daemon's, or the edit not yet written. */
  readonly items: StagedItems;
  /** The daemon's changed-Card flags for that set (while an edit is unwritten, those still true of it). */
  readonly changed: readonly ChangedItem[];
  /** How many items a Send would carry. */
  readonly count: number;
  /** An edit is not yet written. */
  readonly writing: boolean;
  /** The Send in flight, or sent and not yet in the room's model ("Sending #N…"); else null. */
  readonly sending: number | null;
  /** The Send this page made that the daemon answered queued, not yet in the room's model ("Send #N queued"); else null. */
  readonly queued: number | null;
  /** A Send request is in flight: nothing stages or unstages until it settles. */
  readonly busy: boolean;
  /** The Environment is not online: nothing stages and nothing is sent (VW-4). */
  readonly disabled: boolean;
  /** The next Send's number: the model's, or past the last Send this page made if the model lags. */
  readonly next: number;
  /** The last refusal; cleared by the next edit or Send. */
  readonly error: StagedError | null;
  /**
   * Replace the staged items with `fn(items shown)`, for `card` when the edit
   * is a Card's. Ignored while a Send is in flight (its items are being
   * cleared) or the Environment is not online. `hooks.onRefused` runs if
   * the daemon refuses the write (to give his words back), `hooks.onWritten`
   * once a write carrying the edit is stored. Answers whether the edit was
   * taken (false while nothing can stage, or when it changes nothing).
   */
  edit(fn: (items: StagedItems) => StagedItems, card?: CardId, hooks?: EditHooks): boolean;
  /** Send everything staged as Send #`next`. */
  send(): void;
}

/** What an edit runs once its write settles. */
export interface EditHooks {
  /** The daemon refused the write. */
  readonly onRefused?: () => void;
  /** A write carrying the edit is stored. */
  readonly onWritten?: () => void;
}

interface Confirmed {
  readonly staged: StagedSet;
  readonly changed: readonly ChangedItem[];
}

const EMPTY: Confirmed = { staged: { revision: 0, items: EMPTY_ITEMS }, changed: [] };

/** A refusal or an unreachable Environment, as one line. */
function failureLine(error: unknown, what: "staging" | "send"): string {
  const not = what === "send" ? "Not sent" : "Not staged";
  if (error instanceof Refused) {
    if (error.refusal.code === "stale-revision") {
      return what === "send"
        ? "Your staged items changed on another device: check them, then Send again."
        : "What you saw was already sent: the room is reloading; stage again.";
    }
    return `${not}${LABEL_JOIN}${error.refusal.error}`;
  }
  if (error instanceof Unreachable) return `${not}: the Environment cannot be reached.`;
  return `${not}${LABEL_JOIN}${String(error)}`;
}

/** The PEM prefix as the daemon names it (`crates/compiler/src/staged.rs`). */
const PEM_PREFIX = "-----BEGIN … KEY";

/**
 * Whether `text` holds `prefix` as the daemon's credential matcher finds it:
 * at the start of a word (after anything but a letter, digit or `_`), or a
 * PEM key header for the PEM prefix.
 */
export function holdsCredential(text: string, prefix: string): boolean {
  if (prefix === PEM_PREFIX) return /-----BEGIN (?:[A-Z0-9]+ )*KEY(?![A-Za-z0-9])/.test(text);
  for (let at = text.indexOf(prefix); at >= 0; at = text.indexOf(prefix, at + 1)) {
    if (at === 0 || !/[A-Za-z0-9_]/.test(text.charAt(at - 1))) return true;
  }
  return false;
}

/** The prefix a credential refusal names: "… (it starts like sk-): …". */
function refusedPrefix(line: string): string | null {
  return /\(it starts like (.+?)\):/.exec(line)?.[1] ?? null;
}

/**
 * The Card whose staged text a credential refusal names: the one staged text
 * of his (own words, a reply, a Prototype note) holding the refused prefix,
 * on a Card. None when no text holds it, more than one does, or it is a
 * Prototype note: the dock says it then.
 */
export function credentialCard(items: StagedItems, line: string): CardId | null {
  const prefix = refusedPrefix(line);
  if (prefix === null) return null;
  const holders: (CardId | null)[] = [];
  for (const [id, c] of Object.entries(items.cards)) {
    if (c === undefined) continue;
    const texts = [
      ...(c.answer?.choice.kind === "text" ? [c.answer.choice.text] : []),
      ...c.replies.map((r) => r.text),
    ];
    for (const text of texts) if (holdsCredential(text, prefix)) holders.push(id);
  }
  for (const note of items.proto) if (holdsCredential(note, prefix)) holders.push(null);
  return holders.length === 1 ? (holders[0] ?? null) : null;
}

/** `room`'s staged items in `effort` on `environment`, from its room model. */
export function useStaged(
  environment: EnvironmentId,
  effort: EffortId,
  room: string,
  model: Model<"room">,
): Staged {
  const view = model.data;
  const disabled = model.connection?.kind !== "online" || view?.readOnly != null;
  // The newest of the room's model and the last write's answer (revisions only climb).
  const [written, setWritten] = useState<Confirmed | null>(null);
  const fromModel: Confirmed | null =
    view === undefined ? null : { staged: view.staged, changed: view.changed };
  const confirmed =
    written !== null && (fromModel === null || written.staged.revision > fromModel.staged.revision)
      ? written
      : (fromModel ?? EMPTY);

  const [pending, setPending] = useState<StagedItems | null>(null);
  const [error, setError] = useState<StagedError | null>(null);
  const [writing, setWriting] = useState(false);
  // The number of the Send request in flight, or null.
  const [sendingNow, setSendingNow] = useState<number | null>(null);
  // The last Send this page made, and whether the daemon answered it queued.
  const [sent, setSent] = useState<{ n: number; queued: boolean } | null>(null);

  const items = pending ?? confirmed.staged.items;
  // Edits build on the newest items shown, even two in one tick.
  const latest = useRef<StagedItems>(items);
  if (pending === null) latest.current = items;
  const queued = useRef<StagedItems | null>(null);
  const inflight = useRef(false);
  const base = useRef(confirmed.staged.revision);
  base.current = confirmed.staged.revision;
  // The revision a Send names: the one the set he sees is stored at. The
  // page's own edit moves it as soon as it is stored, before the next draw
  // (ticket 59); another device's never does until it is drawn. Null once his
  // edit was refused, until the page draws what is stored in its place.
  const seen = useRef<number | null>(confirmed.staged.revision);
  if (pending === null) seen.current = confirmed.staged.revision;
  // The Card whose edit is in flight, and the one queued after it.
  const cardInflight = useRef<CardId | null>(null);
  const cardQueued = useRef<CardId | null>(null);
  // What to give back if the write in flight, or the one queued after it, is refused.
  const giveBackInflight = useRef<(() => void)[]>([]);
  const giveBackQueued = useRef<(() => void)[]>([]);
  // What to run once the write in flight, or the one queued after it, is stored.
  const writtenInflight = useRef<(() => void)[]>([]);
  const writtenQueued = useRef<(() => void)[]>([]);
  // A Send request in flight: edits wait (its items are being cleared).
  const sendingRef = useRef(false);
  // Send was pressed while a write was in flight: it goes once the write is stored.
  const wantSend = useRef(false);
  const doSend = useRef<(revision: number) => void>(() => undefined);
  const nextRef = useRef(1);
  const refresh = model.refresh;

  const flush = useCallback((): void => {
    if (inflight.current) return;
    const body = queued.current;
    const client = clientOf(environment);
    if (body === null || client === undefined) return;
    queued.current = null;
    cardInflight.current = cardQueued.current;
    cardQueued.current = null;
    giveBackInflight.current = giveBackQueued.current;
    giveBackQueued.current = [];
    writtenInflight.current = writtenQueued.current;
    writtenQueued.current = [];
    inflight.current = true;
    setWriting(true);
    const replaced = base.current;
    client
      .call("staged", { params: { effort, room }, body: { base: base.current, items: body } })
      .then(
        (answer) => {
          inflight.current = false;
          giveBackInflight.current = [];
          const written = writtenInflight.current;
          writtenInflight.current = [];
          for (const f of written) f();
          // The write queued next replaces this one: its base is this revision.
          base.current = answer.staged.revision;
          // The answer is the set stored by then: another device's, if it
          // wrote after this one. He has not seen that set, so a Send names
          // the revision his edit was written on, which the daemon refuses.
          seen.current = same(answer.staged.items, body) ? answer.staged.revision : replaced;
          setWritten({ staged: answer.staged, changed: answer.changed });
          if (queued.current !== null) flush();
          else {
            setPending(null);
            setWriting(false);
            if (wantSend.current) {
              wantSend.current = false;
              doSend.current(seen.current);
            }
          }
        },
        (failure: unknown) => {
          inflight.current = false;
          seen.current = null;
          queued.current = null;
          const card = cardInflight.current ?? cardQueued.current;
          cardQueued.current = null;
          const giveBack = [...giveBackInflight.current, ...giveBackQueued.current];
          giveBackInflight.current = [];
          giveBackQueued.current = [];
          writtenInflight.current = [];
          writtenQueued.current = [];
          // A Send waiting on this write does not go: what it would carry was refused.
          if (wantSend.current) {
            wantSend.current = false;
            sendingRef.current = false;
            setSendingNow(null);
          }
          for (const f of giveBack) f();
          setPending(null);
          setWriting(false);
          setError({ line: failureLine(failure, "staging"), card });
          void refresh();
        },
      );
  }, [environment, effort, room, refresh]);

  const edit = useCallback(
    (fn: (items: StagedItems) => StagedItems, card?: CardId, hooks?: EditHooks): boolean => {
      if (sendingRef.current || disabled) return false;
      const next = fn(latest.current);
      if (next === latest.current) return false;
      latest.current = next;
      queued.current = next;
      cardQueued.current = card ?? null;
      if (hooks?.onRefused !== undefined) giveBackQueued.current.push(hooks.onRefused);
      if (hooks?.onWritten !== undefined) writtenQueued.current.push(hooks.onWritten);
      setError(null);
      setPending(next);
      flush();
      return true;
    },
    [flush, disabled],
  );

  // Never below a Send this page made: a lagging model then refuses cleanly instead of reusing a number.
  const next = Math.max(view?.sends.next ?? 1, (sent?.n ?? 0) + 1);
  // Sent and not yet in the model: until the room's next number moves past it,
  // "Send #N queued" when the daemon answered it queued, else "Sending #N…".
  const lagging =
    sent !== null && view !== undefined && view.sends.next <= sent.n && model.refusal === undefined;
  const sending = sendingNow ?? (lagging && !sent.queued ? sent.n : null);
  const queuedNow = lagging && sent.queued ? sent.n : null;
  nextRef.current = next;

  // The Send itself, on the revision he sees (`seen`).
  doSend.current = (revision: number): void => {
    const client = clientOf(environment);
    if (client === undefined) {
      sendingRef.current = false;
      setSendingNow(null);
      return;
    }
    const expected = nextRef.current;
    const carried = latest.current;
    client.call("send", { params: { effort, room }, body: { expected, revision } }).then(
      (answer) => {
        // The daemon cleared the sent set at the next revision: so does this
        // page, at once, so an edit made before the room is fetched again
        // builds on nothing staged, never on the items just sent.
        latest.current = EMPTY_ITEMS;
        base.current = revision + 1;
        setWritten({ staged: { revision: revision + 1, items: EMPTY_ITEMS }, changed: [] });
        setPending(null);
        setSent({ n: answer.n, queued: answer.queued });
        sendingRef.current = false;
        setSendingNow(null);
        void refresh();
      },
      (failure: unknown) => {
        sendingRef.current = false;
        setSendingNow(null);
        // A credential-looking text is said on the Card that holds it, as staging does.
        const card =
          failure instanceof Refused && failure.refusal.code === "credential"
            ? credentialCard(carried, failure.refusal.error)
            : null;
        setError({ line: failureLine(failure, "send"), card });
        void refresh();
      },
    );
  };

  /**
   * Sends everything staged. Pressed while an edit is still being written (his
   * own words staged as he left the box for Send), the Send goes as soon as
   * that write is stored, on its revision, so it carries them; when another
   * device wrote right after it, the Send is refused.
   */
  const send = (): void => {
    if (
      view === undefined ||
      clientOf(environment) === undefined ||
      disabled ||
      sendingRef.current ||
      sending !== null
    ) {
      return;
    }
    const unwritten = inflight.current || queued.current !== null;
    const revision = seen.current;
    // His edit was just refused: the page is about to draw that, and why.
    if (!unwritten && revision === null) return;
    setError(null);
    sendingRef.current = true;
    setSendingNow(next);
    if (unwritten) wantSend.current = true;
    else if (revision !== null) doSend.current(revision);
  };

  return {
    items,
    changed:
      pending === null
        ? confirmed.changed
        : stillChanged(confirmed.changed, confirmed.staged.items, pending, cardsOf(view)),
    count: stagedCount(items),
    writing,
    sending,
    queued: queuedNow,
    busy: sendingNow !== null,
    disabled,
    next,
    error,
    edit,
    send,
  };
}
