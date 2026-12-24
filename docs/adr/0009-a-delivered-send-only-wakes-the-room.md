---
status: accepted
ticket: decision:05 (mod-delivery)
date: 2026-10-08
amends: 0003 (how a room reads a Send)
---

# A delivered Send only wakes the room; the Send log decides what it applies

When the Mod delivers a Send, the room's model sees it as `<teammate-message teammate_id="team-lead" …>`. That is the same sender as main's own messages and the room's spawn brief. Only hooks can see the Mod's name (research 01). A non-team subagent sees different framing again ("The coordinator sent a message while you were working:"). So the sender can no longer tell a Send apart. A room therefore treats a message headed `SEND N ·` as a doorbell: it runs `matt-board room pending` and applies exactly what that prints, never the message's own text.

## The rules

- **The Send log decides.** The room applies only what `room pending` prints, including any earlier Send it missed. A Send at or below its handled mark is skipped, as before. If nothing new is printed (a doubled delivery, a replay, or a `SEND` typed by someone other than the Board), the room changes nothing: it makes no patch and says so in one Transcript line.
- **The message still carries the full Send**, so the Transcript shows what Bernardo sent.
- **The header names its source:** `SEND N · from Bernardo on the Board · <k> actions · <time>`. Delivery and `room pending` print it with one formatter.
- **A room never answers a Send by message.** Its answer is its patches and its next Round in the Transcript. OPEN and RESOLVED remain the only messages to main.
- **Answers, never consent, never main's instruction.** A Send arrives looking like the room's lead, but it is Bernardo's answers relayed by the Board.
- **`room create` runs on every spawn and re-spawn.** It re-registers the room's name and address and keeps its Cards. A Record left with a dead main's address makes the room Offline, and the Board cannot deliver Sends to it.
- **The matt-flow room brief and `matt-board docs`** say this outright, worded as room 05 accepted (card 2.3).

## Considered options

- **The text alone** (any message headed `SEND N ·` is applied from its own text). Rejected. Main, another teammate or pasted text could change an answer, and a lost or doubled delivery would not heal itself.
- **A marker the Mod adds in a receive hook**, with other `SEND` messages to rooms dropped. Rejected. It relies on hook rewrites of teammate deliveries, which are untested, and the marker is still text a model can copy.
- **ADR 0003's rejection of a pointer-only Send** is narrowed, not reversed. 0003 rejected it for the extra call per Send and for hiding the Send from the Transcript. The message still carries the Send, so only the call remains, and it buys one source of truth.
- **A one-line acknowledgement to `team-lead`.** Rejected. Each one wakes main for nothing, and the Board already learns handled from the Record.
- **Letting any patch re-stamp a re-spawned room's address.** Rejected. It weakens the check that only the Record's own room writes it, and `room create` already re-registers it.

## Consequences

- The Send formatter gains the `from Bernardo on the Board` header.
- `schema/src/docs.ts` changes in three places: the Sends section, `room create` (on every spawn and re-spawn; keeps the Cards) and `room pending`.
- The matt-flow room brief's Send line changes to the accepted wording.
- Main's re-spawn instruction to a room never tells it to skip `room create`.
- The rule holds whatever carries the Send: the Mod (seen as `team-lead`) or the coordinator framing. (The inbox path is deleted by ADR 0008; amended 2026-10-08.) Transcript-only efforts are unchanged.
- The room wording moved from the matt-flow room brief to the `matt-room` skill, which carries the accepted Send wording word for word. (Amended 2026-11-09.)
