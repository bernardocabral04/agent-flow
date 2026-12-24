---
status: accepted
ticket: 08
date: 2026-09-25
---

# Rooms publish Cards and take numbered Sends; the Transcript stays a full fallback

A room publishes every Round twice: as Cards in its Record, written only through the Board's command (ADR 0002), and as the same Round in markdown in its Transcript. Answers from either path land on the same Cards. Bernardo's Sends reach the room through the only lever an outside process has, the teammate's inbox file (research 01). The Board's own numbered Send log is the durable record, so a Send is never lost to a dead or re-spawned room. A room resolves only when Bernardo accepts its Resolution card. After that it writes the same files, and sends main the same message, as matt-flow does today.

## The protocol

- **Cards.** A Card follows grill-with-ui's question shape (research 02): id, Round, title, body, optional lettered options, a recommendation with its why, depends-on links, status (open, answered, deferred, reopened), a thread, the recorded answer, `updated` (the recommendation changed since Bernardo last looked) and `durable` (ADR-worthy). The Record's header carries the ticket, the room name, working or waiting, and the last handled Send. grill-with-ui's terms list is dropped: the room writes `CONTEXT.md` and the Board shows it, so there is one glossary.
- **Actions, all staged into one Send.** Answer (accept the recommendation, pick an option, or free text), thread, defer, reopen, explore (the room fills a pros/cons table), Wrap up, Prototype feedback, and acceptance of the Resolution card. Nothing reaches a room except a Send. Staged items are the Board's own display state, never the effort's, and they follow Bernardo between the Mac and the phone. The last edit wins, and it is shown live on the other device.
- **Files.** _Amended by [ADR 0004](0004-effort-history-from-status-records.md): both files now live in the effort's folder in the Board's directory, not in `.scratch/`._ Both files sit in the effort, next to the brief. The room writes `.scratch/<effort>/rooms/ROOM-NN-RECORD.json`, and only the room writes it. The room creates it as its first act, and the command stamps the room's address from its environment: team `session-<first8>`, profile config dir, and main's session id. `ROOM-NN-SENDS.jsonl` is the Send log, and only the Board writes it.
  _Amended by ticket 08b (2026-10-01, research 06): on CLI 2.1.286 the session team is named once at startup, from the process's startup id, and never renamed, so after a --resume, --session-id, /clear or in-session /resume it is not `session-<first8>` of main's session id. The Board resolves a room's team as the startup team of main's process together with the stamped main process (pid and procStart)._
- **Sending.** Send is enabled only while the Record says waiting and every earlier Send is handled, so one Send is in flight at a time. It unlocks again after 5 minutes of "working", so a room that forgets to acknowledge cannot lock Bernardo out. For each Send, the Board:
  1. Appends it, numbered, to the Send log.
  2. Checks that main's process is alive with that session id and that the room's name is in `teams/<team>/config.json` members. Sidecar metas survive dead rooms, so they prove nothing.
  3. Only if both checks pass, appends one entry to the room's inbox under the CLI's `mkdir` lock, with `from: "matt-board"` and a readable body headed `SEND N ·` that lists every action.
  _Amended by [ADR 0009](0009-a-delivered-send-only-wakes-the-room.md): the header reads `SEND N · from Bernardo on the Board ·`, and a delivered Send only wakes the room, which applies what `matt-board room pending` prints, never the message's text._
- **Acknowledging.** On a Send, the room first patches itself to working. It then writes one final patch: the recorded answers, thread replies and the next Round, plus `waiting` and `handled: N`.
- **Replay.** A room, first spawned or re-spawned, reads `ROOM-NN-RESOLVED.md` first, then its Record, then applies every Send in the log numbered above its handled mark. A Send to a room that is not running is therefore logged without an inbox write, shown as queued, and applied when the room is back.
- **The Transcript.** Every Round is also printed at the end of the room's turn. Answers typed there are recorded on the Cards marked "via transcript", with no Send number. If an item Bernardo staged sits on a Card that has since changed, it is flagged "Card changed since you staged this" and kept until he Sends it or drops it.
- **Resolution.** When nothing is left to ask, the room posts a Resolution card: the decision in one paragraph, the ADR title or "no ADR, terms only", and its terms. Wrap up tells the room to take its own recommendation on every open Card and go straight to that card, which lists what it assumed. Terms go into `CONTEXT.md` as they settle, not at the end. When Bernardo accepts the card, the room writes, in this order:
  1. the ADR;
  2. `ROOM-NN-RESOLVED.md`;
  3. the Record marked resolved, with the ADR path and `handled`;
  4. the message to main, unchanged: `RESOLVED NN — <ADR path>`.

  The Board treats the room as resolved if either file says so, and its Cards become read-only. Main's side does not change.
  _Amended by [ADR 0004](0004-effort-history-from-status-records.md) (orchestrator ruling at spec review, 2026-09-30): the Board takes state only from Records, so only the Record makes a room resolved, live and under the scrubber alike (ADR 0002). A re-spawned room reads its RESOLVED file and completes its Record, which closes the crash window this line covered._
- **Prototypes.** A prototype room follows the `prototype` skill's guidelines: it states the question, picks the Logic or UI branch, builds structurally different variants with a switcher, and writes in domain language. It always delivers **one self-contained file**, which the Board embeds and links per ADR 0001 and research 05. The Record carries the prototype's question, branch, file, a version the room bumps on each revision, and a note. Bernardo reacts through a Prototype feedback thread and through ordinary Cards, for example "Which variant?". At resolution the room captures the file on a throwaway branch, per the skill, and names that branch in the Record, the Resolution card and the ADR. Grilling rooms get no Visualize.
- **Without the Board.** matt-flow checks once, at charting, for the Board's command. If it is missing, the briefs say "Transcript only" and rooms run exactly as they do today.

## Considered options

- **Board only, the Transcript a pointer.** Rejected. The fallback exists for when the Board is down or a room was re-spawned, so it needs the full questions.
- **The Board parsing the Transcript into Cards.** Rejected. It turns free text into guessed Cards, and it contradicts ADR 0002.
- **Rooms posting patches to the Board over HTTP.** Rejected. A room could not post a Round while the Board was down.
- **`from: "user"` on the inbox entry**, as claupit does today. Rejected. From 2.1.280 on, the CLI marks it forged (`verified="false"`, shown as "user (unverified)"), and a later CLI could harden against it. `matt-board` is honest and carries no flag. Neither sender is ever consent.
- **A pointer-only Send** ("read Send N with the command"). Rejected. The room would need a tool call per Send, and the Transcript would not show what Bernardo sent.
  _Narrowed by [ADR 0009](0009-a-delivered-send-only-wakes-the-room.md): the message still carries the full Send for the Transcript, but the room applies only what the Send log prints._
- **Refusing a Send to a room that is not running.** Rejected in favour of queueing it in the Send log. Replay already exists, and Bernardo should not have to Send twice.
- **Staged items per device** (grill-with-ui's localStorage). Rejected. Bernardo reads on the phone and Sends from the Mac.
- **A Finish button available at any time** (grill-with-ui). Rejected. The grilling skill resolves only on Bernardo's confirmation, and Wrap up covers the long tail without silent assumptions.
- **grill-with-ui's Visualize** (a background subagent drawing `visual.html`, with stale/drawing/queued and Redraw), and Visualize in grilling rooms. Rejected in favour of the `prototype` skill run by the room itself. Feedback is the request to revise.
- **Embedding a UI prototype's live dev server** (the `prototype` skill's preferred sub-shape A). Rejected. Every prototype is one self-contained file the Board embeds and links, as ADR 0001 established.
- **The Record or Send log in the Board's own data folder.** Rejected. It splits an effort's record across two places, and every room would need the Board's path.

## Consequences

- grill-with-ui's patch engine, atomic write, tolerant event reader and seq/handled replay are reused under MIT, with Jason Ku's notice kept (research 02). The Board is the single writer of each Send log, so it allocates numbers under one process.
- Ticket 10 gains Records and Send logs as sources. It owns how a dead room, a queued Send and a dead main show as Requires attention.
- Ticket 11:
  - It must say what guards a room's inbox.
  - Records and Send logs sit in `.scratch/`, which git tracks, so it must rule on credential answers.
  - It must secure the Board's Send endpoint and the prototype origin.
- Ticket 12 must find `.scratch/<effort>/rooms/` when it finds an effort.
- Ticket 13 lays out Cards, the thread, staged items, the "Card changed" flag, the queued state and the embedded prototype.
- The map's "prototype pipeline" item is mostly settled: the room builds the prototype, and its Record attaches it. Only where the Board serves it from remains.
- The matt skills need a new room brief:
  - publish each Round through the command and in the Transcript;
  - Sends arrive as `SEND N` (_amended by [ADR 0009](0009-a-delivered-send-only-wakes-the-room.md): from whoever delivers them, applied only from `room pending`_);
  - replay the log on start;
  - resolve only on an accepted Resolution card.

  Main's "room is open" notice gains the room's Board link.
