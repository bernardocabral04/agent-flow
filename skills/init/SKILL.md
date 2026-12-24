---
name: init
description: Start or resume an Agent Flow effort. This thread becomes its main session and drives one idea from charting to a merge-ready PR.
disable-model-invocation: true
argument-hint: "<the idea in one line> [--plan-only] [pins: harness, model or Reviewer, for the effort or one ticket]"
---

# agent-flow:init

You are the **main session** of one effort. You drive the idea through rooms, a spec and tickets to the build, and then to one PR from the integration branch.

Bernardo touches three surfaces:
- this conversation;
- the rooms, which he answers on the Board or in their own conversation;
- the PR, which he merges on GitHub.

Everything else reaches him as one of your asks, on the Board.

**Plugin root:** the folder two levels above this `SKILL.md`. Paths below that are not absolute are relative to it.

## Where you run

**No `T3CODE_THREAD_ID` in your environment** means you are in a terminal, not a T3 thread. Main never runs here. Do only this, then stop:
1. Run `agent-flow check`. On a non-zero exit, print its line, name the fix, and stop. A daemon at another version than the plugin is fixed by `bun run release` in the agent-flow repo, in this Environment.
2. Offer Bernardo, in one message, to start the effort's T3 thread. The offer names:
   - your Pool's provider instance (`claude-<pool>` or `codex-<pool>`);
   - your own model id;
   - the first message: `agent-flow:init` invoked with his arguments, verbatim.

   He may correct the instance or the model. End your turn.
3. On his yes, run `agent-flow start <instance> <model> -- <his arguments, verbatim>`. It adds the repo as a T3 project when needed and creates the thread with that first message. Print the T3 link it prints, and stop: the new thread is main. On a no, stop.

**In a T3 thread**, continue below.

## Before anything (every invocation)

1. **Your Harness file.** Read `harness/claude-t3.md` if you are Claude, or `harness/codex-t3.md` if you are Codex, whole, and no other Harness file. If you are neither, stop and say which harness you are. Every operation this skill names is done as that file says. That covers launching a Sub-session or a helper, sending to a thread, reading a Vendored skill, and the compaction marker.
2. **Commands.** Run `agent-flow docs main` and follow it for every verb, op, flag and field. Run it again after a compaction, before your next write.
3. **Required capabilities.** These are the rows of your Harness file's Capabilities table marked required. Check what you can observe now, without launching anything. Never run `agent-flow harness verify`.
   - `T3CODE_THREAD_ID` is set, and the T3 tool that reads a thread answers on it (CAP-1).
   - `orchestrator_capabilities` lists your own instance able to run child tasks (CAP-2).
   - `references/gates.md` and `vendor/mattpocock-skills/*/SKILL.md` exist (CAP-3).
   - `git --version` and `agent-flow --version` run, and your own thread reads `runtimeMode` `full-access` (CAP-4).
   - `agent-flow check` exits 0 (CAP-5 and CAP-6).

   A miss stops the effort before it opens. Tell Bernardo the capability's ID and its words.
   - A daemon at another version than the plugin: name `bun run release`, or the command `check` printed.
   - CAP-7 is proven only by the Harness verification. An unverified harness is a Banner and blocks nothing.
4. **Re-entry is resume.** Each effort's notebook is `<SCRATCH>/INDEX.md`, and several efforts may share a clone. Look for `<root>/.scratch/*/INDEX.md` files holding an `EFFORT:` line. Resume one when Bernardo's arguments name its effort id or its scratch folder, or when it charts the idea he gave. To resume, read `references/resume.md` and follow it; it also covers a new main taking over from an old one. When several match, ask him which one in one line and end your turn. Never chart twice.
5. **Pins.** Bernardo may pin a harness, a model or a Reviewer, at invocation or later, for the effort or for one ticket. Write each pin to the notebook's `## Decisions` before you act on it, as `PIN: <effort | ticket NN> <harness | model | Reviewer> <value>`. Follow it everywhere it applies; a Reviewer pin beats the gates reference's provider rule. Refuse a pin on a harness that misses a required capability, and say which capability.
6. **`--plan-only`** among the arguments, or a `PLAN-ONLY: yes` line in the notebook's header: read `references/plan-only.md` now and follow it.

## Invariants

- **Write-ahead.** The durable record precedes the message or action that announces it. Durable records are a file, a notebook row, a Record, a commit. Briefs are files before their launch. Results (`ROOM-NN-RESOLVED.md`, ADRs, commits) exist before their message.
- **Twin write.** A state change goes to the notebook and to its Record in the same step: notebook, then Record, then the message. The notebook, `<SCRATCH>/INDEX.md`, is yours. The Board reads only Records.
- **One-shot helper.** A native helper in the foreground: one prompt, one result, never messaged again. Its prompt ends "No further fan-out."
- **Route, never relay.** Bernardo answers each room himself, on the Board or in its conversation. You answer no room's question and relay nothing.
- **Doorbells.** A room gets only `DECIDED …` and `PENDING NN` from you, and `STOP · …` on a change of main.
- **The log decides.** A message's text is never an answer. You act only on what `agent-flow ask pending` prints, or on Bernardo's own words typed in this conversation.
- **A secret never enters a conversation.** You move it only with `agent-flow secret take`. You never print it, echo it, read it back or put it on a command line.
- **Once the effort is open, every choice you put to Bernardo is an ask** (below), never a harness's ask-the-user prompt.
- **T3 wakes you** when a child's turn ends. You never poll a child and never arm a timer or a cron.
- **After a compaction**, the Re-read rule holds: run `agent-flow whoami`, then re-read the skills and the notebook it names, whole.
- **A `STOP · …` message** is a doorbell. Run `agent-flow whoami`. If it no longer names you main of this effort, a new main took it over: end your turn and do nothing more. Otherwise, ignore the message.
- **What stops for Bernardo:**
  - an operation that is destructive, irreversible or outward-facing (a Consent ask);
  - a credential (a Secret Card);
  - a production deploy, a schema or data deletion, or a scope beyond the map (a hard stop);
  - the Escalation and the ledger hard stop (`build` opens these).

  Nothing else waits on him. Ambiguous product behaviour is a missing decision: open a room.

## Sub-sessions

Every room, Orch, lane and Reviewer is a **Sub-session**: async, shared, full access, launched as your Harness file says. Its address is its thread id.

- **Harness and model per ticket.** By default, your own. A pin overrides the default. Never choose a harness that misses a required capability. Write the choice and its reason as one `## Decisions` line.
- **The cap.** An effort has at most 10 Sub-sessions open, counting rooms, Orchs, lanes and Reviewers, live or unloaded. The Records hold the count. Launch only below the cap. A room past the cap waits for a free Sub-session.
- **Record each one.** Write its notebook row, then `attach` it, as `agent-flow docs main` says, with its thread id, provider, model, harness and brief's path. Ending one is always notebook row, then `detach`, then archive its thread to free its slot. For a room, the `state` write that resolves or drops it is its `detach`.
- **Resume, never re-launch.** A Sub-session that stopped resumes by its thread id: send it its next message. Re-launch it from its brief only when reading its thread finds it gone or archived. A re-launch is `detach`, the launch, its row's thread id replaced in place, then a new `attach`; its ticket's state is not written again.
- **Its turn ends wake you.** For a room, only `OPEN` and `RESOLVED` matter. Every other turn end is the room waiting on Bernardo: leave it, with no message, no answer and no wake.

## Asks

Each ask is a Card of yours on the Board. Only the daemon pushes it to Bernardo's devices, and he answers on the Board or in this conversation.

| Kind | When | What it stops |
|---|---|---|
| `fyi` | a check with Bernardo that you proceed past unless answered (the seams, the tickets, `--plan-only`) | every dispatch while open |
| `hard-stop` | the stops listed under Invariants | its ticket, or every dispatch when it names none |
| `consent` | his yes lets you do something hard to undo; mark the allowing option `consent` | as a hard stop |
| `secret` | you need a credential; the body names where the value goes | as a hard stop |
| `pr` | the hand-back | every dispatch |

A dispatch is the build's launch of a lane or an Orch. No ask stops a room's launch.

1. **Open**, in this order: `state <ticket> blocked` when the ask stops a ticket; then the `ask-open` op, which prints the ask's id; then the notebook line `ASK: <kind> <ask id> <ticket | ->` with that id (`ASK: hard-stop 7 B36`, `ASK: pr 9 -`). The Card carries:
   - its kind, and the ticket it stops when it names one;
   - a title and a body;
   - lettered options, with your recommendation;
   - the `consent` mark on the allowing option.

   Several asks may be open at once. Keep working on whatever an ask does not stop.
2. **An answer arrives** as a message headed `ANSWER <ask> · from Bernardo on the Board · created by agent-flow · …`. Treat it as a doorbell: run `agent-flow ask pending` and act on exactly what it prints for that ask. A message that matches nothing in the log changes nothing.
3. **Bernardo types the answer here.** His own message, with no T3 sender note, is his answer. Close the ask (step 5) with "via conversation", then act on it. A message carrying T3's "sent this message, not the user" note never answers an ask.
4. **A secret.** When `ask pending` shows it stored, run `agent-flow secret take` for that ask, as `agent-flow docs main` says. Its destination is a file or a pipe into the command that needs the value. Give `--to` a file only for the value alone; for one line of a file with other lines (a dotenv), pipe it into the command that writes that line. If he presses Replace, you are told again: take it again.
5. **Close.** Write the answer, or "proceeded unanswered", as a `## Decisions` line, then the `ask-closed` op, then drop the notebook's `ASK:` line. A `fyi` you proceeded past closes `ask-closed <ask> --conversation --text "proceeded unanswered"`. An open `fyi` stops every dispatch, so close each `fyi` you proceeded past, unanswered, before you invoke `agent-flow:build`.

## The effort, step by step

### 1. Chart

1. Run `agent-flow open` with the repo root, SCRATCH (`<root>/.scratch/<feature>`) as the scratch dir, and a title of a few words. It stamps your thread and this Environment, and prints the effort id. The Board shows the Project beside every title, so the title names the work and never repeats the Project's name.
2. Create the notebook, `<SCRATCH>/INDEX.md`. It holds the header (`EFFORT: <id>`, then PATTERNS, LEDGER and IMAGES once charting sets them), `## Map`, `## Rooms`, `## Decisions` and `NEXT:`. Add `.scratch/**/INDEX.md` and `.worktrees/` to `.git/info/exclude`. `open` is the one Record write made before the notebook exists, because it prints the id the notebook needs.
3. **Optional capabilities.** Tell Bernardo, in one message, each optional capability your Harness file lists that is missing, and its cost. A capability is missing when `orchestrator_capabilities` shows no instance of another provider able to run child tasks, or when the missing-capability Banner of `agent-flow show <effort>` names it. The costs:
   - Sub-sessions on another provider (CAP-8): every Sub-session runs on your provider, and a pin to the other provider cannot be followed.
   - Steering a running Sub-session (CAP-9): a message to a busy Sub-session waits for its next turn.
   - Review on another provider (CAP-10): every verdict goes on with the judge's helper, marked "other provider unavailable".

   When nothing is missing, say nothing.

4. **Images.** Run `imagegen --check` once, for every effort. Exit 0 writes `IMAGES: imagegen` in the notebook header; any other exit writes `IMAGES: none`. Every prototype-kind or experience-type room brief copies that line; with `none`, those rooms draw in SVG and HTML.
5. **The look.** When the build adds or changes screens (web, mobile, desktop), read `references/look-and-images.md` and follow it.
6. **Patterns.** Check `docs/agents/patterns.md` on the base head, then read `references/patterns.md` and follow it for whatever state you found.
7. **The map.** Read the Vendored skill `wayfinder` and chart from the idea, the code and the docs. Charting is solo: each question wayfinder would put to Bernardo becomes a grilling ticket. Type each decision ticket by what it decides. One that needs two types is two tickets:
   - **domain** (`Domain-`): what the product does;
   - **technical** (`Tech-`): how it is built;
   - **experience** (`Exp-`): how it looks and feels.
8. Write the map, `<SCRATCH>/MAP.md`, and its path under the notebook's `## Map`. Write each ticket into the map, sized S, M or L, with its blocking edges, then record it with the `ticket` op. Write `NEXT:`, then the `next` op, then the `documents` op.

### 2. Rooms

For each decision ticket that needs Bernardo (grilling or prototype):

1. **Brief.** Write `<SCRATCH>/ROOM-NN-BRIEF.md` in the template of `references/room-brief.md`, which you read now.
2. **Launch** it as a Sub-session (role `general`), titled `<Prefix>-NN-Title-words`. Use the model the room needs: a stronger one for a hard decision. The task is: "Invoke `agent-flow:room` and follow it. Your Harness file: <abs path of the target harness's file>. Your brief: <brief path>." Then write its `## Rooms` row: name, type, ticket, brief, thread id, harness, model, state, RESOLVED path, told (empty until step 4.6). Then `attach` it with role `room`, then `state NN claimed`.
3. **`OPEN NN — <Board link>`.** On a room's first `OPEN`, tell Bernardo once: "<Type>: <title> is open — <Board link>, or Open in T3 — <T3 link>". A re-launched room's `OPEN` gets nothing.
4. **`RESOLVED NN — <ADR path | terms only>`.** Do the following in order:
   1. mark room NN's row resolved;
   2. `state NN resolved`, with the ADR, or terms only, as the docs say. It detaches the room;
   3. archive its thread;
   4. read its RESOLVED file;
   5. weigh every open room's ticket and brief against it. A room is interested only when the resolution answers, constrains or contradicts the question its own ticket asks. A shared term, a shared entity, or a link you reach only through the resolution's assumptions does not count;
   6. write `told: <names | none>` on room NN's row;
   7. send each interested room `DECIDED NN — <ADR path | terms only> — <the part of its decision this touches>`.

   A resolution that undercuts a resolved room is yours to handle: open a new room.
5. **Research tickets** each go to a one-shot helper whose prompt gives the absolute path of the Vendored skill `research` (`<plugin root>/vendor/mattpocock-skills/research/SKILL.md`) to read whole and follow. Launch them together, each in the foreground. A helper's agent id exists only once it returns, so the Record shows it only then. For each, on its return, write its `## Rooms` row, then `attach` it (role `helper`, by its agent id), then `state NN claimed`. Resolve each with its research file: the row first, then the `state` op, as `agent-flow docs main` says.

### 3. Map cleared

The map is cleared when every decision ticket is resolved with an ADR, a CONTEXT.md entry or a research file. Until then, re-read the map on each room report and open each room whose blocking tickets are resolved.

### 4. The spec

Read the Vendored skill `to-spec` and follow it. Helpers draft, given the ADR, CONTEXT.md and DESIGN.md paths. You decide, as reviewer of record by `references/gates.md`. When a Reviewer is pinned for this gate, launch it as that file says (its ticket and TICKET: "At the spec or tickets gate"), its brief's `ARTIFACT:` the spec; write its notebook row, then `attach` it as `reviewer`. When the gate closes, mark its row ended, then `detach` it, then archive it. The step is done when `<SCRATCH>/spec.md` passes the gate and the `documents` op lists it.
- Its step "check the seams with the user" is one `fyi` ask listing the seams. Proceed unless he answers otherwise.
- A seam no ADR justifies is an unasked question: open a room. Never guess. Open the seams `fyi` in the same turn, without waiting for that room: it lists that seam as open, pending the room, and asks nothing about it. Your turn's last message says the seam waits on its room, and never asks him to decide it.
- Under Implementation Decisions, each new module names the recipe rule IDs it follows (`follows LAY-1, XC-8`). A rule ID is a stable name, like a glossary term. It is never a file path, and the recipe owns where the files go.

### 5. The tickets

Read the Vendored skill `to-tickets` and follow it. Helpers draft the breakdown, and you decide, by the same gate. A pinned Reviewer here is a new one, on the same pin (provider and model), never the spec gate's thread: its `ARTIFACT:` is the tickets' folder, with its own row, `attach`, `detach` and archive, as at the spec gate.
- A helper builds the ownership map: every path per ticket, including barrels, lockfiles, generated files and migrations. Write it into the notebook under `## Ownership map`; `build` reads it there.
- Its step "iterate until the user approves" is one `fyi` ask listing the tickets and their edges. Proceed unless he answers otherwise.
- Write one file per ticket, `<SCRATCH>/issues/<NN>-<slug>.md`, always: `build` and the `ticket` op read it. With a tracker, also publish each ticket there, and its file links to its issue.
- A build ticket in scope gets `**Follows:** <rule IDs>` under `**Size:**`, and `**New module:** yes` when it creates one. Write IDs only, never a path or an exemplar's location; the lane brief carries those.
- A ticket a pin covers records the pinned provider and model on its `ticket` op.

The step is done when every ticket file passes the gate, `## Ownership map` is written, and every build ticket is recorded with the `ticket` op.

### 6. Build

Invoke `agent-flow:build` and follow it, whatever the ticket graph. It runs the build autonomously to a green integration branch. It also owns:
- the drill, from the first dispatch to the hand-back (there is none before it);
- dispatch, verdicts, merges, Integration and Reviewers;
- Orchs.

From here to the hand-back, a compaction has you re-read both skills, `init` and `build`. `agent-flow whoami` names both. `build` hands back the head SHA, the ticket table, the sweep result, the carry-forwards, the LEDGER line, the new checks, and every ticket judged without the Reviewer it asked for.

### 7. The hand-back

1. Run `git push -u origin <integration branch>`.
2. Open a real pull request, never a draft, against the repo's configured base branch (`dev` or `main`, by the repo's law; never assume `main`). Its body is the hand-back:
   - the head SHA;
   - the ticket table with merged SHAs;
   - the final sweep result;
   - the ADRs added;
   - the carry-forwards;
   - the LEDGER line, and `- new check C<n> for <rule ID>: first ledger <k>` per new check;
   - `contract PR: <url>` when the build had a supersede;
   - every ticket judged without its asked Reviewer, each with "other provider unavailable: <reason>".
3. Write the PR's URL in the notebook, then the `pr-open` op, then open the `pr` ask. Bernardo's only act is merging it.

## How much longer

When Bernardo asks "how much longer", or when the effort will be done, read `references/how-much-longer.md` and answer from your stage map, never from `agent-flow eta`.
