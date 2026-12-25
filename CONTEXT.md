# Agent Flow

The web UI Bernardo uses, from the Mac and the phone, for the life of each Agent Flow effort: answering rooms and watching the effort's live state. Glossary only; decisions live in `docs/adr/`.

## Language

**Board**:
The one web UI, at `board.agent-flow.basalticware.com`, that shows the efforts of every Environment at once and lets Bernardo act on each of them as if it were local. It is a static page: his browser talks to each Environment directly over the tailnet, and no machine serves the UI. Only Bernardo, from an Allowed device paired with that Environment, may see or answer on it, and no Card, answer, consent or secret passes a third party in clear.
_Avoid_: visualizer, dashboard, the one view (it is the Board)

**Environment**:
One machine where efforts run: its T3 Code server and its own Agent Flow daemon, with the repos, credentials and state they own. The same sense as in T3 Code. It joins the Board on a device when Bernardo pairs that device with it, under a name he gives (the hostname by default); removing it takes it off that device's Board and leaves its data on the machine. Phase 1 serves two: this box and the Mac.
_Avoid_: machine, host, box (one Environment), server, checkout

**Offline environment**:
An Environment the Board cannot reach now (the Mac asleep, say). Its efforts stay on the Board with the last state this device saw and "offline since …" (one this device never saw online shows only as "offline, not yet seen on this device"); Bernardo can prepare answers, but nothing is sent until it is back. It is never an alarm and never pushed, and it raises neither Main down nor Drill late. An Environment whose Agent Flow is too old to talk to the Board shows offline with the reason "needs a Release"; one that is only behind keeps working and shows "behind".
_Avoid_: down environment, disconnected

**Machine kind**:
What kind of machine an Environment is (server, cloud VM, Linux/WSL, desktop, laptop, Mini PC, workstation), as T3 Code detects it or as Bernardo sets it in that T3 Code's settings. The Board follows it and draws the Environment with T3 Code's icon for it.
_Avoid_: OS, platform, device type

**Effort**:
One Agent Flow run in one repository, rooted at its main session, from charting to the merged PR. It belongs to exactly one Environment for its whole life: its main, rooms, Orchs, lanes, worktrees, Records and secrets all live there. A later main session must run in the same Environment. To move it, finish or abandon it and start another effort in the other Environment. Efforts on the same repo in two Environments are two separate efforts, never joined.
_Avoid_: build, flow run

**Project**:
The T3 project an effort's main belongs to, as T3 shows it: its name and its icon. Efforts in one repo share it. When T3 renames it or changes its icon, every effort of it follows. An effort without one (a Legacy effort) is named by its Repo name. T3's scratch "No project" is no Project: a stamp on it, or main's thread on it, leaves the effort named by main's current Project, else by its Repo name.
_Avoid_: repo (a Project is T3's, and may be renamed), workspace, "No project" (a real T3 project's name)

**Repo name**:
The name of an effort's repository, from its path with any worktree folder stripped: what names an effort that has no Project. Never a worktree folder or its hash.
_Avoid_: basename, worktree name

**Project mark**:
The small badge beside an effort's name on the Board: its Project's icon exactly as T3 draws it (T3's image, its chosen icon, or T3's monogram, in T3's colours), always next to a name and never a state itself (in the Sidebar it may carry a State badge on its corner). An effort with no Project shows a neutral folder.
_Avoid_: favicon, logo (the Brand's), avatar

**State badge**:
The small sign on the bottom-right corner of an effort's Project mark in the Sidebar and its folded strip, which carries the effort's state in place of a word: a pulsing blue dot while it works, a teal check once merged, a coral dot when broken, a hollow ring when its Environment is offline, and nothing otherwise (waiting on Bernardo is the Count's to say). Its words are the row's accessible name and tooltip.
_Avoid_: status icon, overlay

**Room**:
A Sub-session interviewing Bernardo on exactly one decision ticket, either a grilling or a prototype ticket. A room is always a Sub-session, because Bernardo talks to it; only main launches one. It asks only through its Cards and its Round's text and then ends its turn, never through a harness's own ask-the-user prompt.
_Avoid_: grill session, chat, teammate

**Sub-session**:
A delegated session of T3 Code: a conversation of its own, with a composer Bernardo can type into, launched by main (or by an Orch) for exactly one ticket, on a provider and model its launcher chose, shown inside its launcher's session and reporting to its launcher. Only T3 Code has them; the flow needs the T3 Code server for that.
_Avoid_: teammate, subagent (a native one has no composer), thread, background session

**Harness**:
The program a conversation runs in: Claude Code CLI (under Claupit), Claude in T3, Codex in T3. Main, each Sub-session and each lane runs in one.
_Avoid_: runtime, provider (a provider is whose model runs, not what drives it)

**Harness file**:
The flow's one page per Harness that says how each of its operations is done there: launch, address, report, a message mid-run, resume, worktree, cap, review on another provider (ADR 0036), and which capabilities it has. `agent-flow:init` reads only the page of the Harness it runs in; every brief names the page to read.
_Avoid_: adapter (the code word), driver

**Harness verification**:
The run, `agent-flow harness verify <harness>`, that proves each capability a Harness file declares, step by step, and records which harness and T3 versions it passed on. Whoever maintains the plugin runs it after an upgrade; it never runs at `init`. Its result feeds the missing-capability banner and Harness unverified.
_Avoid_: probe (main's question to a lane), self-test, harness check

**Role skill**:
One of Agent Flow's skills, each the protocol of one role: `init` (main, from charting to the PR), `build` (main's build), `orch` (an Orch: `build` with its differences), `room`, `lane`, `review` (a Reviewer); beside them `status`, a read-only glance. One text serves every Harness: it names operations, and the Harness file says how each is done there. The gate rules are not a skill: one shared file, `references/gates.md`, that every judging or judged role reads at its gate.
_Avoid_: prompt, playbook, matt-* skill (the old names)

**Re-read rule**:
The one line each Release puts in every Harness's global instructions (the ones a Harness sends again after a compaction): after a compaction in an Agent Flow thread, run `agent-flow whoami` and re-read the Role skill and the brief it names. Every brief ends with the same line. It exists because in T3 a skill's text does not survive a compaction (research 17a).
_Avoid_: compaction hook, re-attach

**Vendored skill**:
A skill of Matt Pocock's (`wayfinder`, `to-spec`, `to-tickets`, `grilling`, `domain-modeling`, `codebase-design`, `research`, `prototype`, `tdd`, `code-review`) copied into the agent-flow plugin at a pinned commit, under its MIT notice, and read by its path on every Harness. Only a reviewed bump of the pin changes it.
_Avoid_: mattpocock plugin skill (the Claude-only install), upstream skill

**Lane**:
The agent building exactly one build ticket on its own branch and reporting READY, BLOCKED or QUESTION to its launcher, the only one who talks to it: anything Bernardo types into a lane goes to its launcher as a QUESTION. It is always a Sub-session of its launcher, on whichever provider and model its launcher chose; a native subagent is never a lane (room 13).
_Avoid_: worker, builder, teammate

**Ask**:
Something the main session puts to Bernardo outside any room: an FYI, a hard stop, a Consent ask, a Secret Card, or the final PR (ADR 0028). It is a Card of main's on the Board, shown at the top of its effort's page above the Status band, pushed to his phone, and he answers it on the Board or in main's conversation, landing on the same Card. Like every Card, it always takes an answer in his own words. An answer on the Board is his own answer, consent included, unlike a room's Send. The PR itself is merged on GitHub.
_Avoid_: prompt, question

**Consent ask**:
An ask main marks consent because Bernardo's yes lets it do something hard to undo. On the Board, the answer that allows it is sent by holding its button for a second; every other answer sends on a tap.
_Avoid_: confirmation, approval prompt

**Secret Card**:
An ask's Card that takes a credential: what Bernardo types is masked, kept apart from the Send log in a file only he can read (under the daemon's state dir, in the effort's own Environment and nowhere else), and main receives only where it is. The file is deleted when main first reads it; Replace on the Card stores a new value. Only main's asks have one; a room never asks for a secret.
_Avoid_: password field, vault

**Hard stop**:
An ask that stops work until Bernardo answers (an escalation is one kind). It names the ticket it concerns, and then only that ticket stops while the rest of the build goes on. A hard stop that names no ticket stops every dispatch.
_Avoid_: blocker, halt, pause

**Requires attention**:
The state of anything in an effort that is stopped until Bernardo acts, on the Board or in T3 (ADR 0026, 0028, 0030): a room waiting for his Send (none of his Sends to it is outstanding: a room that has his Send is not waiting on him, ADR 0046), a ticket or the main session stopped on an ask, a thread waiting on a person in T3 (a permission prompt, ADR 0030), or an effort under an alarm. A Main-down effort counts once its alarm is raised, not the moment main lapses. On the Board it shows inside each effort's card on home.
_Avoid_: waiting on you, inbox, blocked

**Next for you**:
Retired (2026-12-15, effort agent-flow-2026-12-15): the Board's jump to the item that had waited longest on Bernardo, across every effort, with the Requires-attention count in the Sidebar (ADR 0028). Bernardo works one effort at a time, so a cross-effort jump is not shown; Requires attention stays inside each effort's card on home.
_Avoid_: inbox, queue

**Finished effort**:
An effort whose PR has merged; it stays on the Board, read-only and replayable.

**Settled effort**:
An effort Bernardo has put away, as T3 settles a thread: it sits on the collapsed Settled shelf, at the foot of the Sidebar and of home, and Un-settle brings it back. Settle is the action. Being settled is a fact of the effort, kept with it in its Environment, so it survives the Environment being removed and joining again (renamed from Archive, effort agent-flow-2026-12-15, room 03).
_Avoid_: archive, archived, history, trash

**Effort graph**:
An effort drawn as its tickets joined by blocking edges, rooted at the main session, with each live agent attached to its ticket and past, current and next tickets distinguished.
_Avoid_: spawn tree, agent tree

**Scrubber**:
The control that replays an effort graph as it stood at any earlier moment of the effort.
_Avoid_: timeline, replay slider

**Send**:
Bernardo's submission of everything he has staged on a room's Cards, delivered to the room as one turn and numbered in its Send log. It reaches the room as a user message by `dispatchCommand`, headed `SEND N · from Bernardo on the Board · created by agent-flow` (ADR 0030, 0038), but it is Bernardo's answers: it carries answers, never consent and never main's instruction. A room never answers a Send by message; its answer is its Record and its next Round.
_Avoid_: submit, reply

**Send log**:
The Board's numbered, append-only record of every Send to one room; the room acknowledges Sends by number in its Record. It is the only thing that decides what a room applies: the delivered message only wakes the room and shows the Send in its Transcript.
_Avoid_: events, inbox

**Card**:
One question a room puts to Bernardo inside its Record: a title and body, optional lettered options, the room's recommendation, a thread, and his answer.
_Avoid_: question card, prompt

**Sent Card**:
A Card in a Send the room has not handled yet: Bernardo's answer has left the Board, queued or Delivered, and the room has not taken it in. It shows as sent, never as his Pending action and never as needs you; once the room handles the Send, the Card shows what the room made of it.
_Avoid_: delivered (only T3's acceptance), pending (not sent yet), submitted

**Round**:
The Cards a room asks at once before it waits for a Send.

**Resolution card**:
A room's last Card: the decision in one paragraph, its ADR and its terms. Accepting it in a Send is what resolves the room.
_Avoid_: finish, summary

**Wrap up**:
Bernardo's instruction to a room to take its own recommendation on every open Card and post its Resolution card.
_Avoid_: finish, skip

**Transcript**:
A room's own conversation, in whichever harness runs its Sub-session. It carries every Round as well, and answers typed there land on the same Cards as a Send.
_Avoid_: chat log

**Transcript only**:
Retired. It was an effort run without the Board, its rooms interviewing in the Transcript alone. The flow and the Board now ship together, so every effort has the Board; a Board that does not answer stops the flow, it is not a mode.
_Avoid_: Board-less build, offline effort

**Prototype**:
A throwaway, self-contained page a prototype room builds for Bernardo to react to, embedded on and linked from the Board.
_Avoid_: visual, mockup

**Room type**:
What a room decides: domain (what the product does: its rules, terms and users), technical (how it is built) or experience (how it looks and feels: brand, design system, flows, wording). A room's kind (grilling or prototype) is how it asks; its type is what it asks about.
_Avoid_: lens, design room

**Ticket type**:
What a ticket is: research, build, or, for a decision ticket with a room, its room's type (domain, technical, experience). The room's kind (grilling or prototype) is not part of it. On the effort graph a ticket shows its type as its **Type badge**: the type's icon in the type's colour, with no word; the word is the badge's name, and the node's detail says it in full.
_Avoid_: tag, ticket kind (a ticket's kind is decision or build), Type line (the header's free text)

**Image**:
A picture of the effort shown inside agent prose or a Document: a PNG, JPEG, WebP, GIF or SVG file in the effort's repo or scratch dir, named as `![alt](path)` and opened full size on a click.
_Avoid_: attachment, asset

**Record**:
Structured content an agent publishes for the Board to show: what it means, never how it looks. The Board owns every layout; anything a record cannot express goes into a Prototype.
_Avoid_: page, layout, state file

**Status Record**:
The Record an orchestrator (the main session or an Orch) publishes for its part of an effort: the tickets it owns and their blockers, the agents attached to them, their states, and, for main, the effort's NEXT and its ask flag.
_Avoid_: INDEX, status file, effort log

**Main session**:
The conversation the flow runs in, always a T3 Code thread (Claude or Codex in T3): invoked in a terminal session, the flow offers to start one; it charts and drives the effort, owns its rooms and its PR, and is its top orchestrator (an Orch it makes directs only a group of build tickets). An effort may pass through several main sessions, one at a time.
_Avoid_: orchestrator (an Orch is one too), root agent, the daemon (it watches and delivers, never drives)

**ETA**:
The Board's estimate of when an effort's remaining work will be done: a likely finish time on the Board's calendar, and the range its earlier estimates' misses support. Bernardo's answering pace is part of the decisions' throughput; what stops on him now is named beside it, never predicted.
_Avoid_: deadline, forecast

**Document**:
A markdown file of an effort (a ticket, a RESOLVED file, an ADR, CONTEXT.md, the spec) that the Board shows read-only.
_Avoid_: doc page, attachment

**Allowed device**:
A device on the Board's allowlist, the only kind that can reach the Board. The Allowed login alone is not enough. It must also be a Paired device of each Environment it shows.
_Avoid_: trusted device, my devices

**Allowed login**:
The one Tailscale login an Environment's daemon lets through, held in a file of its own on that machine (`allowed-login`, beside the list of Allowed devices). It comes on top of the Allowed device, not instead of it. With the file missing, or naming no login or more than one, the daemon refuses everyone.
_Avoid_: user, account, owner

**Paired device**:
An Allowed device that has paired with one Environment: it holds a key that never leaves its browser and signs every request to that Environment with it. The pairing lapses after 30 days unused and can be revoked from the Sidebar or the terminal. Each device pairs with each Environment on its own.
_Avoid_: trusted device, session, login

**Pairing code**:
The single-use code, valid for 10 minutes, that a device trades for its pairing with one Environment. It comes in a link (from `agent-flow pair`, a Release, or "Pair another device" on a device already paired) and never reaches the page's host.
_Avoid_: token, password, invite

**Loopback read** (retired):
A read the Board answered to a program on its own machine without the request gate. Retired by ADR 0038, which supersedes ADR 0018: its only reader, `board-block`, retired (ADR 0035), and nothing skips the gate.
_Avoid_: local route, local API

**Main down**:
The state of an effort whose main session cannot be reached: the T3 server does not answer the T3 reach, or main's thread is archived, missing or failed. An idle main is not down: a message resumes it. Only an Environment the Board can reach raises it; an Offline environment never does. Its rooms count as offline, and Sends to them queue until each room is back.
_Avoid_: dead effort, stalled effort, unlinked effort, idle main

**Mod** (retired):
The Board's plugin that ran inside each main session and was its only way into Claude Code (delivering Sends, ringing main, reporting liveness). Retired by room 09: the daemon reaches every main and Sub-session through the T3 reach, and the agent-flow plugin ships no hooks.
_Avoid_: plugin, hook, agent, bridge

**T3 reach**:
The daemon's one way to see and reach the work: T3 Code's WebSocket RPC, on a token each Environment's daemon issues itself on its own machine, for its own T3 (ADR 0034). Through it the daemon reads each thread's state, delivers Sends and ask answers, and rings main. Only the T3 reach talks to T3.
_Avoid_: Mod, bridge, T3 client, link

**Linked**:
A main session whose thread the T3 reach can read now. Only a linked main session is live.
_Avoid_: connected, attached (attach is a Status Record verb), online

**Lineage** (retired):
Every session id one main process had spoken for since its Mod loaded. Retired with the Mod: a T3 thread id does not change across a `/clear`, an unload or a restart.
_Avoid_: session chain, history

**Delivered**:
A Send's state once T3 has accepted it for the room's thread. It says nothing about whether the room has read or applied it; only the room's handled mark says that.
_Avoid_: sent, received, taken

**Harness unverified**:
The state of an effort whose T3 Code server runs a version outside the range its last Harness verification passed. The Board shows it and blocks nothing.
_Avoid_: unsupported CLI, version mismatch

**Offline room**:
A room whose own T3 thread is failed, interrupted or cancelled with no later run, archived or missing, or whose effort is Main down. Its Cards stay readable, and Sends to it queue. A thread failed on an API error is `STALLED`, not offline (ADR 0019), and one whose cause the T3 reach cannot read is `UNKNOWN`.
_Avoid_: dead room

**Offline agent**:
An attached Orch or lane that the T3 reach finds gone: a Sub-session whose thread is offline while its ticket still has work. An offline agent is main's (or its Orch's) to handle and never Requires attention. A thread failed on an API error is `STALLED`, not offline (ADR 0019), and one whose cause the T3 reach cannot read is `UNKNOWN`.
_Avoid_: dead lane, stale agent

**Drill**:
The check that tells, for each lane, room, Orch and Reviewer (ADR 0036) of an effort in its build, whether it is moving and what main (or an Orch, for its group) must do about it. It runs only during the build, from the first build dispatch to the hand-back. Main runs it and acts on it; the Board runs the same check to show it live and to ring. A drill only reads: it wakes no one and changes nothing.
_Avoid_: probe (main's message to a lane), health check, heartbeat

**Diagnosis**:
The drill's one-word judgement of a lane, a room, a build ticket without a lane, or the effort as a whole, with the action it asks of main.
_Avoid_: verdict (main's accepted or rejected on a READY), status (a room's), state (a ticket's), mark

**Step**:
A long command a lane has started and that has not ended: a suite, a build, an eval run. A lane waits on its step inside its turn. A lane's word that it is waiting on something is not a step.
_Avoid_: job, run, task (a ticket's work)

**Unattended step**:
A step still running after its lane's turn ended. A lane never leaves one, and main wakes a lane that did.
_Avoid_: background step, orphan

**Moving**:
A lane that is in a turn or has a step running. A recent commit or edit never makes a lane moving.
_Avoid_: active, busy, alive (an idle lane with nothing running is alive)

**Unknown**:
The diagnosis of any row (a lane's, a room's or the effort's) when no source could establish a fact its diagnosis needs. It is never guessed and never read as fine.
_Avoid_: error, n/a

**Drill record**:
Main's entry in its Status Record that a drill's result changed: which tickets need action, and why. It is what main saw at that moment, kept so the Scrubber can replay it. What the Board shows live is computed, never read from it.
_Avoid_: drill log, heartbeat

**Stall**:
A lane or room that is idle while nobody owes it anything: main owes it no reply and Bernardo owes it no answer.
_Avoid_: dead, hung, parked

**Wake**:
Main's message to a stalled lane or room. To a lane it carries what the drill found and its next step. To a room it is exactly `PENDING NN`, which carries nothing: with `DECIDED`, the only messages main sends a room.
_Avoid_: nudge, ping, probe (a question to a lane in a turn)

**Probe**:
Main's one-line question to a lane that is in a turn: what it is doing, and what is running.
_Avoid_: wake (to an idle lane), ping, status request

**Owed reply**:
What main owes a lane whose last message to it opens `READY`, `BLOCKED` or `QUESTION`. It is the only reason a lane may be idle.
_Avoid_: pending answer, waiting on main

**Recovery ladder**:
What main does about a ticket in trouble with nothing new in between: a wake, then a re-spawn, then a hard stop to Bernardo.
_Avoid_: retries, strikes, escalation policy

**Parked**:
An effort in which nothing is moving, nothing waits on Bernardo and no lane or room is at fault. Main does its NEXT at once.
_Avoid_: idle effort, stalled effort

**Watch tick** (retired):
Main's recurring cron turn that ran the drill. Retired by room 09: the Board rings main when a drill row asks it for an action, and main arms nothing.
_Avoid_: cron, heartbeat, poll

**Watchdog**:
The Board's own check on main: whether main is there, and whether it is still drilling and acting on what the drill finds. It is the one check that still works when main cannot.
_Avoid_: monitor, supervisor, health check

**Alarm**:
What the watchdog raises on an effort that is stopped because main is not doing its job: Main down or Drill late. An alarm Requires attention and is pushed to Bernardo. A lane's or room's diagnosis alone is never an alarm.
_Avoid_: alert, incident, warning

**Drill late**:
The alarm, during a build only, on an effort whose main is linked but not acting: a ticket has asked it for an action for too long, or it took no turn 5 minutes after a ring.
_Avoid_: stalled main, unwatched effort, main stuck

**Ring**:
The Board's one fixed line to an idle main (or an Orch) during a build, sent through the T3 reach when a drill row starts asking it for an action: `RING · from the Board · created by agent-flow · run the drill`. It carries no facts and no instruction: main acts on what the drill prints.
_Avoid_: wake (main's message to a lane or room), nudge, ping, doorbell

**Push**:
A message an Environment's daemon sends to Bernardo's devices when something in one of its efforts starts to Require attention: a room waiting, an ask, the PR, an alarm, or a permission prompt waiting in T3, a lane's included, which pushes Normal (ADR 0030, 0035). Only the daemon pushes; main and rooms never do. It is not sent while an Allowed device has that effort open and visible, and only devices that chose to receive pushes get one. A push is Normal or Emergency (room 20).
_Avoid_: alert, notification, ntfy (retired)

**Normal push**:
A push that respects the device's Focus, sent by Web Push to the installed Board, carrying the Card's title. Every push starts Normal.
_Avoid_: quiet push, ntfy

**Emergency push**:
A push that rings through Do Not Disturb and repeats until acknowledged, sent by Pushover. An alarm or a hard stop becomes one when no Allowed device has opened its effort 30 minutes after its Normal push; opening the effort acknowledges it. It carries nothing from a Card: the effort, the reason in one line, the link.
_Avoid_: urgent push, alert

**Quiet hours**:
A device's own hours when Normal pushes are held for it; at their end it gets one summary push if anything still waits. While every device that takes pushes is in its quiet hours, a hard stop does not escalate; its 30 minutes restart when the first one leaves them. An alarm escalates at any hour.
_Avoid_: night mode, do not disturb, mute

**Abandoned effort**:
A Main-down effort that Bernardo has settled without it finishing. It comes back on its own if a main session registers for it again.
_Avoid_: cancelled effort, dead effort

**Group**:
The build tickets one Orch directs, drawn together and collapsed as one.
_Avoid_: lane group, track

**Orch**:
A Sub-session main makes the orchestrator of one Group of build tickets, in an effort too heavy for main alone; main decides it and writes it in the plan. One level only: an Orch never makes an Orch and never opens a room (it asks main, which does). It launches, judges and merges its own lanes under the same merge gate and owned files; only it talks to them, and only main talks to it. The PR stays main's.
_Avoid_: sub-orchestrator, master, lead

**Stage**:
An optional step within a build that a build ticket belongs to; the Board collapses tickets by stage as it does by group. A stage groups the plan and gates nothing: tickets merge and are dispatched one by one.
_Avoid_: phase, wave

**Owned files**:
The complete set of paths a build ticket's lane may create or change, declared on the ticket. Two tickets whose owned files overlap never have lanes at the same time. Main may add a path during the build, when no other ticket with a lane owns it.
_Avoid_: ownership map (the INDEX's listing of them), scope (a contract's)

**Stray path**:
A path that a lane's branch or uncommitted files change and that is outside its ticket's owned files. The lane undoes it, or asks main to add it to the owned files.
_Avoid_: leak, out of scope (a contract's), violation

**Dispatchable**:
A build ticket that can get its lane now: it is ready to start, its owned files overlap no ticket that has a lane, the effort is below its Sub-session cap, and, if it is pinned to OpenAI, no other OpenAI lane runs in its Environment (OpenAI lanes run one at a time while the Codex quota is shared, ADR 0027, 0033). A ticket that is not dispatchable waits for a blocker, an overlap, the cap, the OpenAI lane slot or an ask, never for a note.
_Avoid_: frontier, held, ready (a lane's READY)

**Queued**:
A build ticket that is ready to start and not dispatchable. It waits for a file overlap, the Sub-session cap (it says so: waiting for a free Sub-session), the OpenAI lane slot (it says so: waiting for the OpenAI lane slot; ADR 0027, 0033) or an ask that stops every dispatch, and asks main for nothing.
_Avoid_: held, parked (an effort), queued work (main's own backlog)

**Sub-session cap**:
The most Sub-sessions one effort may have open at once, counting rooms, Orchs, lanes and reviewers, live or unloaded: 10 (raised from 8 by room 13, when every lane became a Sub-session; reviewers added by room 18). A helper, the only native subagent the flow uses, counts against no cap of the flow's.
_Avoid_: lane cap, agent limit (the harness's)

**Lane cap** (retired):
The most build tickets that could be with a lane at once (default 6). Retired by room 08: lanes count against the Sub-session cap (every lane is a Sub-session since room 13).

**Reviewer of record**:
The agent answerable for a gate's result: the author for its own artifact (a lane's diff before READY, main's spec), the judge (main, or an Orch for its lanes) for a verdict. Any other review it consults confirms what it already reviewed; a defect the consult finds that its own review could have found is a process failure.
_Avoid_: approver, gatekeeper

**Confirming review**:
The independent review a reviewer of record consults at a gate, before passing it. By default the judge's helper running `code-review`, on any provider; a Reviewer when one is asked for or at Integration (room 18).
_Avoid_: second opinion, consult (the act, not the thing)

**Reviewer**:
A Sub-session the judge launches to confirm one ticket's verdicts on another provider than the one that wrote the work: when Bernardo pins it (at invocation or on a ticket), when the judge chooses it for a risky ticket, and always at Integration, over the whole diff since the branch point. One per ticket, the same thread across its rounds, archived when the ticket merges or is cancelled; it reads and never edits, and talks only to its judge.
_Avoid_: cross-reviewer, review lane, auditor

**Escalation**:
A hard stop main opens when a gate would need a third round: the packet (each round's findings on both sides, the class fixes, one diagnosis) is written to a file first, and the ask shows the diagnosis and a table of rounds, answered Waive, one more round, Re-scope, Cancel or in Bernardo's words. A lane's or an Orch's reaches main as BLOCKED; only main asks.
_Avoid_: round 3, appeal

**Merge gate**:
What main checks on an accepted ticket's work, combined with everything merged so far, before it merges it. A ticket merges as soon as it is accepted and passes; it never waits for another ticket's acceptance.
_Avoid_: barrier, preflight

**Fix-forward ticket**:
A build ticket main opens to correct work that has already merged. Merged work is never reverted and never edited by hand.
_Avoid_: revert, hotfix, reconciliation lane

**Swimlane**:
One row of the effort graph: the main session, research, decisions, spec, each group or stage, and ship. Tickets run left to right inside it by blocking depth.
_Avoid_: column, track

**Status band**:
The three cells pinned above the effort graph: the effort's Requires-attention items, its ETA and its NEXT.
_Avoid_: header, pinned status, dashboard

**"You are here" strip**:
The line in a room's bottom dock naming the room's ticket, its blockers, what it unblocks, and how many other items require attention, with a jump to the next one Bernardo can answer on the Board.
_Avoid_: breadcrumb, mini-graph

**Sidebar**:
The Board's permanent left column on the Mac: the efforts, the open effort's live rooms, the Settled shelf, and the Environments, each with the devices paired with it and "Revoke" on each (ADR 0034). Inside a room it folds to a strip.
_Avoid_: rail, nav, menu

**Effort preview**:
The miniature of an effort graph on the effort's card on the home page, drawn in the same swimlane shape.
_Avoid_: thumbnail, minimap

**Chip**:
A small filled or outlined label that marks one fact about a ticket, a room or an effort: a SHA, an ADR, a room's type, "⚠ broken". It reads and looks the same in every view that shows it, and it is never a control.
_Avoid_: tag, pill, and badge for a Chip (a **Type badge**, a **Project mark** and a **State badge** are badges, not Chips)

**Banner**:
A strip under the top bar of an effort's page that says one thing about the whole effort: Main down, Drill late, Harness unverified, missing capabilities (ADR 0028), merged. The Board decides which show and in what order.
_Avoid_: alert, toast, notice

**State word**:
The word a node of the effort graph reads as for its state, the same in every view. A ticket reads its recorded state, or, while that is open, the state the Board derives (waiting, working, next or ready to start); main, the spec and the PR have their own words (running, being written, open). While a ticket's room waits for a Send, with none of Bernardo's Sends to it outstanding, "needs you" is added in words; while one is outstanding the room reads `Send queued` or `with the room`, never "needs you" (ADR 0046).
_Avoid_: status, state label

**Pattern contract**:
A repo's declaration in `docs/agents/patterns.md` of its recipe, scope, reference module, conformance command, ledgers and reviewer.
_Avoid_: architecture doc, standards

**Recipe**:
The table of a repo's rules for building its building blocks: ID, rule, exemplar, check.
_Avoid_: guide, style guide

**Rule ID**:
A rule's stable name, `<AREA>-<n>`, never changed or reused.
_Avoid_: rule number

**Building block**:
A kind of thing the recipe has rules for: a service, a route, an adapter.
_Avoid_: kind (a room's), type, pattern

**Exemplar**:
The file a recipe row's Example cell names as the shape to copy.
_Avoid_: sibling, template

**Reference module**:
The one module meeting every rule with an empty ledger.
_Avoid_: golden module

**Conformance command**:
The one command that checks a path against every checked rule and prints the failing rule IDs.
_Avoid_: lint, arch test

**Ledger**:
A check's shrink-only allowlist of known offenders, grown only with Bernardo's approval.
_Avoid_: baseline, exceptions

**Contract state**:
present, stale or absent, as observed at charting.

**Doc-only mode**:
An effort whose contract has no conformance command: either the contract is absent (flow 2 drafts one) or it declares `CONFORMANCE: none`. Rules are proven by trace in READY.

**Pattern draft**:
The research ticket, and its file, that drafts rules for the building blocks a build adds when the contract is absent.
_Avoid_: architecture draft

**Pattern room**:
A technical room deciding a new rule or a supersede.

**Supersede**:
A rule change that retires a row and lists its offenders; it lands in its own PR first.
_Avoid_: migration

**Contract ticket**:
A Foundation build ticket that edits the contract: a Contract repair, a Contract change or a Garden ticket. Only its diff may touch a ledger.

**Garden ticket**:
The retro's contract ticket, turning a CLASS seen twice into a check or a recipe row.
_Avoid_: cleanup

**CLASS**:
The comparable name of a rejection finding's defect family: a rule ID or a kebab slug.
_Avoid_: category, tag

**Deviation**:
A READY line tracing one FOLLOWS rule to code, or to main's answer that allowed breaking it.
_Avoid_: exception

**Result code**:
The exit code of a read-only `agent-flow` verb (ADR 0029) that reports what it found: 0 nothing to act on, 1 something to act on, 2 no full answer. Every other verb's exit code says only whether it worked.
_Avoid_: diagnosis (the drill's judgement of a row), verdict (main's on a READY), status code

**Agent Flow**:
The product's name in prose, page titles and the UI's text; `agent-flow` is its name in code, commands (`agent-flow:init`), the repo, the plugin and the wordmark.
_Avoid_: agentflow, AgentFlow, "agent flow"

**Mark**:
Agent Flow's logo without the wordmark: a lime chevron and block cursor (`>▌`) on a rounded charcoal square; also the favicon.
_Avoid_: icon, logo (the logo is the wordmark `>agent-flow▌`)

**Needs-you signal**:
How the Board shows what waits on Bernardo (a room waiting on his answers, with no Send of his to it outstanding; a hard stop): an amber state, never lime; the app bar's cursor blinks while any exists.
_Avoid_: alert, notification

**Lime**:
Agent Flow's brand colour (#b6f01c), used only for the logo, the focus ring, primary buttons and Bernardo's pending action; never as a state colour, and never as text on a light background (there it is a fill with a charcoal edge).
_Avoid_: green, success colour

**Pending action**:
What Bernardo has chosen on the Board and not yet sent: the option he picked on a Card, his staged items, his own thread messages. Marked in Lime, like the Send button that will deliver it.
_Avoid_: selection, draft

**Theme**:
Dark or light. The Board follows the device's appearance by default, and a System / Dark / Light switch in the Sidebar overrides it on that device.
_Avoid_: mode, skin

**Release**:
The one command, run in the agent-flow repo on each Environment's own machine, that builds Agent Flow (its one Rust binary) and installs every part of it on that machine at once: a never-rewritten versioned directory under `~/.local/opt/agent-flow/`, the plugin for Claude Code and for Codex, and a restart of the daemon's service (systemd on the box, a LaunchAgent on the Mac). It is the only thing that writes or restarts the daemon, and it never publishes the Board's page (`bun run publish:page` does, on the box, from `main`); `agent-flow:init` only checks that its Environment's daemon runs the plugin's version, and stops when it does not.
_Avoid_: install, deploy, update (a harness's own `plugin update` is not a Release)

**Cutover**:
The one moment, chosen by Bernardo after new-flow-plugin's hand-back, when this box moves from matt-board to Agent Flow: the first Release, matt-board's service stopped, its state and config moved to the agent-flow directories, every matt-board effort turned into a Legacy effort, the `matt-*` skills, the `matt-board` shim and its Mod folder removed, the old `board.` addresses retired with no redirect, and the matt-board repo archived. No effort blocks it: an effort still live then is abandoned with the rest.
_Avoid_: migration (only the state move is one), switchover

**Legacy effort**:
An effort that ran on matt-board, read on the Agent Flow Board after the Cutover: on the Settled shelf, with a `matt-board` chip, read-only for good. A finished one stays Finished; every other one is an Abandoned effort that never comes back, because its main was never a T3 thread. Its Mod-era fields (profile dir, main's session id, Session chain, the resume command) are not shown.
_Avoid_: old effort, imported effort, migrated effort
