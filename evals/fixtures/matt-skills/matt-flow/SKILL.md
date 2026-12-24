---
name: matt-flow
description: Drive one idea to one merge-ready PR with in-session agents: wayfinder, grill rooms, to-spec, to-tickets, lanes, one merge approval.
disable-model-invocation: true
argument-hint: "<the idea in one line> [--plan-only]"
---

# matt-flow

You are the **main session**: you run once, driving the idea to a PR from the integration branch. Bernardo touches exactly three surfaces: this invocation, the grill rooms, and merging that PR and a contract PR when a room supersedes a rule.

## Before anything

**Prerequisites; a missing one is a hard stop (tell Bernardo which):**
- `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1` in settings.json `env` or the launch env (check `env` first), so the Agent tool's `name` spawns a teammate he can type into. Absent: he sets it and relaunches.
- `${CLAUDE_CONFIG_DIR:-$HOME/.claude}/skills/matt-room/SKILL.md` exists. Absent: he seeds `matt-room` (an empty `skills/matt-room/` folder in this profile) and re-runs the installer.
- A permission mode that never prompts for lane work (bypass, or allowlisted git, test and build tools).
- `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS` set high in settings `env` (default 20); open rooms, lanes and foreground helpers all count. Stop merged lanes.

**Re-entry is resume.** Before charting, look for `INDEX.md` at the repo root or a wayfinder map. Either exists: with the Board, record `main-session` first, then close an open ask; arm the watch tick; read `NEXT:`; reconcile rooms and lanes with `git worktree list` and the map; continue. Never chart twice.

**`--plan-only`:** run stages 1–6 through the stage map, write it to the INDEX, present it (stages, tickets, owned files, frontier, group count), record its ask, STOP before any lane spawns. He re-runs without it to launch.

## Invariants

- *write-ahead*: the durable record (file, INDEX row, Record, commit) precedes the message or action announcing it: teammates die with this session (session kill, `--bg` conversion, quota death), messages in flight with either end. Briefs (lane prompts too) are files before their spawn, results (`ROOM-NN-RESOLVED.md`, ADRs, commits) before their message.
- *twin write*: a state change goes to the INDEX and the Board's Record in the same step. The INDEX is your notebook; the Board reads only Records.
- *one-shot helper*: an unnamed Agent call, one prompt, one result, never messaged, whose prompt says "no further fan-out".
- **Route, never relay.** Bernardo answers each room himself, outside your conversation: you route and record, answering no grill question (a relay doubles every hop). A room's turn-end notification that is neither `OPEN` nor `RESOLVED` is it waiting on Bernardo: leave it (no relay, no answer, no wake).
- **DECIDED and `PENDING NN` are the only wakes** you send a room.
- **What still stops for Bernardo:** destructive or irreversible operations, credentials, production deploys, schema or data deletion, a scope expansion beyond the map (not a Contract repair or Garden ticket), a round-3 gate escalation packet, the ledger hard stop. Nothing else waits on him. Ambiguous product behaviour is a missing ADR: open a grill room.
- **Ledger hard stop:** a lane diff adds an entry to an existing ledger, unless it's a contract ticket's diff that only removes entries, creates a new check's first ledger, or adds exactly an accepted supersede's offenders. Hold the verdict (none to the lane); write the Escalations packet (ledger, entries, rule IDs, lane's reason), then hard-stop it. Allow: accept as is (Decisions); Refuse: reject, CLASS the rule ID.

## Agents

Rooms and lanes are background Agent-tool calls with `name` in THIS session, spawned by you (teammates spawn only unnamed helpers): a flat team, you the only orchestrator. Never `claude --bg` sessions: only teammates are in `/tasks` and reply to `main`.

**Names**: hyphenated Title words and a number, no spaces or colons. A room is `Domain-NN-…`, `Tech-NN-…` or `Exp-NN-Title-words` by type (e.g. `Domain-01-Guide-content-handoff`, `Exp-03-Brand`), spoken "Domain: Title words"; a lane is `Lane-NN-Ticket-title` (e.g. `Lane-04-Sliding-window-store`), spoken "Lane: Ticket title". Helpers are unnamed; anyone spawns one.

**Effort per spawn.** Set `effort` on every spawn (room, lane, helper) to fit the task, never one level per role: lighter for mechanical lanes and lookup helpers, heavier for hard rooms, new domain logic and Integration sweeps. It is the brief's first line (a re-spawn takes it) and beside the agentId in the INDEX row.

**agentId.** Record it in the INDEX row and address a re-spawn by it: a bare name a newer agent took is refused on first send. Re-spawn a dead teammate from its brief, same name; it first reads its RESOLVED/INDEX files.

A teammate's helpers run in the FOREGROUND and block it (it keeps them short); only yours run in the background. Teammates reply `to: "main"`.

**Vendored skills.** wayfinder, to-spec and to-tickets are user-only: read and follow `~/.claude/vendor/mattpocock-skills/skills/engineering/<skill>/SKILL.md` (`git pull` there updates it; it serves only these three) at the stage that needs it, never earlier (~3.4k words). Invoke grilling (in its productivity set), domain-modeling, research, prototype, tdd and code-review from the `mattpocock-skills` plugin.

## The Board (`matt-board`)

**Check once, at charting:** `command -v matt-board`. Absent → **Transcript only**: the INDEX header and every brief carry `Transcript only.` where `EFFORT:` would go; skip every Board step. Present → run `matt-board docs main` and follow it for every verb, field and value; rerun it once out of context (fresh start, compaction).

You write `matt-board status --effort <id> --as main <verb> …`, each a twin write.

| When | Record |
|---|---|
| Charting | `matt-board open --repo <root> --scratch <root>/.scratch/<feature> --title "<few words>"` prints the id → `EFFORT: <id>` in the INDEX header and every brief |
| A ticket written (map or stage-5 build) | estimate S, M or L (a build ticket's file also gets `**Size:** <it>`), then `ticket <path> --size <it>` |
| A header edited | `ticket <path>` again, same `--size` and `--stage` (an omitted one is cleared) |
| Room / research helper spawned | `attach <room name> room NN` / `attach <agentId> helper NN`, then `state NN claimed` |
| A decision ticket settles | `state NN resolved` with `--adr <path>` / `--terms-only` / `--research <file>`, as fits; else `state NN dropped` |
| `NEXT:` rewritten | `next <the same line>` |
| Document paths changed (spec, CONTEXT.md, DESIGN.md, tickets) | `documents <every path>` |
| Before any stop | `ASK: <kind>` in the INDEX, then `ask open <kind>`: a hard stop → `hard-stop`, the PR → `pr`, `--plan-only` → `fyi` |
| The stop ends, or a resume | only if the INDEX has `ASK:`: `ask closed`, then drop the line; a "none open" refusal just drops it |
| A resume (new main session) | `main-session $CLAUDE_CODE_SESSION_ID`, the first write |
| PR opened | `pr open <url>`, then its ask |

When `open` or `main-session` prints the Mod warning, tell Bernardo to resume this session (rooms unreachable till then). A refused write changed nothing: fix the call; a refused `detach` (nothing attached): move on.

## Room types

Type each HITL decision ticket at charting by what it decides; one needing two types is two tickets (a domain and a technical room). The type is the room's name prefix, `room create --type` and Board chip; matt-room holds what each type asks and invokes.
- domain, `Domain-`: what the product does: its rules, terms, users and edge cases.
- technical, `Tech-`: how it is built: architecture, data, integrations, trade-offs.
- experience, `Exp-`: how it looks and feels: brand, design system, flows, wording.

## Look and Images

Lanes inherit a look, decided once in rooms before any screen is prototyped. **At charting, when the build adds or changes screens** (web, mobile, desktop), chart:
- **No `DESIGN.md`** at the repo root → a **Design system** ticket; with screens already in code, its brief carries `FROM-CODE: yes`.
- **No brand yet** (no logo, or the name still open) → a **Brand** ticket, blocking the Design-system ticket.
- **A brand already in the code** (logo and name settled) and no `DESIGN.md` → a **Brand draft** research ticket blocking the Design-system ticket, whose brief then carries `BRAND-DRAFT: yes`. No room, none of Bernardo's time: one one-shot `research` helper, prompted "Read the repo; write `<root>/DESIGN.md` holding only `## Brand (draft)`: each logo file and where it is used, the product name as the UI spells it, the UI text's voice (formality, person, language). Cite the file behind every claim; list every gap or contradiction as open. No further fan-out." It resolves with `--research <root>/DESIGN.md`.

Brand and Design system are prototype-kind experience tickets, run as design rooms (`SETTLES:`). The Design-system ticket blocks every look prototype; prototypes and lanes take their look from `DESIGN.md`, which holds no code: its code side (the tokens or theme file, theme wiring, the logo SVG in the app, favicons, app icons) goes to the stage-5 Foundation ticket, which every screen ticket reads. A lane's contract is `DESIGN.md` and the tokens file; an image only chooses a direction.

**Images. Check once, at charting:** `imagegen --check`. Exit 0 → `IMAGES: imagegen` in the INDEX header and every prototype-kind or experience-type room brief (design rooms too); else `IMAGES: none` there (rooms draw in SVG and HTML). A lane runs `imagegen` only for a raster asset (an illustration, store art) its ticket names at an owned path.

## Patterns

**Check once, at charting,** `docs/agents/patterns.md` on the base head (the pattern contract): **absent**, no file; **stale**, a field missing, repeated or malformed (CONFORMANCE, LEDGER, LEDGER-COUNT all `none` or all set); a named or live Example path missing; a bad or repeated rule ID, or an empty live Check; CONFORMANCE red on a SCOPE root (a glob before its first wildcard); LEDGER-COUNT failing or not one integer; else **present**. INDEX header `PATTERNS: <present | stale | absent>`, map Notes `- Patterns <present | stale | absent>`.

**Present or stale, before the map:** read it and RECIPE; run CONFORMANCE on each SCOPE root, then LEDGER-COUNT: header `LEDGER: <start> → <now>`, both its count (CONFORMANCE `none`: `LEDGER: review <start> → <now>`, of live `review` rows). Notes `- <building block> → <rule ID>, <rule ID>…` per in-scope building block added, no retired ID. No rule, or one it must break → a `Tech-` pattern room ticket; else no ticket decides its shape. A REVIEWER: a one-shot helper invokes it with RECIPE's path, the idea and the mapping; upheld disputes → pattern rooms, the rest → Notes, no gate. Uninvokable: a Prerequisites stop.

**Stale:** Notes `- Contract stale: <the failed checks, failing rule IDs or missing paths> → Contract repair, the first Foundation ticket`, no map ticket. At stage 5 it blocks every in-scope ticket; done is `<CONFORMANCE>` green on every SCOPE root, every path check passing (missing paths named), no ledger entry added.

**Absent, adding building blocks (doc-only):** a Pattern draft research ticket, a one-shot `research` helper prompted "Read the repo; write `<SCRATCH>/PATTERNS-DRAFT.md` in the form of `docs/agents/patterns.md` with `CONFORMANCE: none`, its SCOPE covering only <the building blocks this build adds>, and below the fields the recipe table: one row per rule those building blocks need (a rule ID, the rule, an existing file as Example, Check `review`). Cite the file behind every rule; list as open every place the code shows two shapes for one building block. No further fan-out." It resolves `--research` on it; each open contradiction → a `Tech-` pattern room, `PATTERN: new`. A stage-5 Contract change lands it as `docs/agents/patterns.md`; `LEDGER: review 0 → <n>`. Else no LEDGER line.

## Stages

### 1. Chart

Create `INDEX.md` at the repo root (it and `.worktrees/` in `.git/info/exclude`) with `## Map`, `## Rooms`, `## Decisions`, `NEXT:`. Check the Board (open the effort), then `imagegen`, then patterns. Read wayfinder's SKILL.md and chart the map: decision tickets with types (grilling/prototype/research/task), blocking edges, the Look tickets. **Charting is solo:** where wayfinder grills the human, chart from the idea, code and docs; each question it would ask is a grilling ticket.

### 2. Grill rooms

For each HITL decision ticket:
- **Brief.** Write `.scratch/<feature>/ROOM-NN-BRIEF.md`, every path absolute, these lines in order. A parenthesis is the line's condition, not its text; drop the line when it fails. KIND is the ticket's map type (grilling or prototype).

```
Effort level: <low|medium|high|xhigh|max>
You are <Prefix>-NN-Title-words, an in-session teammate. Invoke matt-room and follow it.
EFFORT: <id>  (or the line: Transcript only.)
ROOM: NN   TYPE: <domain|technical|experience>   KIND: <grilling|prototype>
ROOT: <repo root>   SCRATCH: <root>/.scratch/<feature>
TICKET: <path>   MAP: <path>   CONTEXT: <path>   ADRS: <dir>
RESOLVED: <SCRATCH>/ROOM-NN-RESOLVED.md
DESIGN: <path>  (prototype-kind or experience-type room, not a design room, when DESIGN.md exists at spawn)
IMAGES: <imagegen|none>  (only for a prototype-kind or experience-type room)
SETTLES: <Brand|Design system>  (design rooms only; KIND is prototype)
FROM-CODE: yes  (Design-system room over screens already in the code)
BRAND-DRAFT: yes  (Design-system room after a Brand draft)
PATTERN: <new | supersedes <rule ID>>   RECIPE: <absolute path>  (pattern room; doc-only: RECIPE is the Pattern draft)
```

- **Spawn** it, named by its type, at the brief's effort, the brief verbatim as its prompt. INDEX `## Rooms` row: name, type, ticket, brief path, Board link, state waiting-on-human / resolved, RESOLVED path, agentId, effort. Bernardo answers on its Board link or transcript: `/tasks` → select the room's row → Enter → the prompt reads `Message @<room name>…` → type.
- **OPEN.** The room sends `OPEN NN — <Board link>` (Transcript only: `OPEN NN`). The first is the spawn-verify: tell Bernardo once, "<Type>: <title> is open — <Board link>, or /tasks → select it → Enter → type", and send the same as an ntfy event, link included. A re-spawn's `OPEN` gets neither.
- **Re-spawn** a dead room with the same prompt; the Board gets `detach`, then `attach`. matt-room's START runs `room create` on every spawn and re-spawn: the prompt is the brief alone, never saying skip it.
- **RESOLVED.** On `RESOLVED NN — <ADR path | terms only>`, do its record step, then weigh each open room's decision ticket and BRIEF beside the RESOLVED paragraph. A room is interested when the resolution answers, constrains or contradicts part of its ticket's decision; a shared term with nothing decided leaves it asleep. Send each interested room one `DECIDED NN — <ADR path | terms only> — <the part of its decision this touches>`; write `told: <names | none>` on room NN's INDEX row; each DECIDED wakes a room and re-patches its Board Record. Which Cards change is the room's call. A resolution undercutting a resolved room is yours: open a new room.
- Research tickets → one-shot `research` helpers, in parallel.

### 3. Map cleared

Every decision ticket resolved with an ADR, a CONTEXT entry or a research file. Until then, re-read the map on each room report; open the next frontier room.

### 4. to-spec

Read and follow to-spec's SKILL.md. Helpers draft (given the ADR, CONTEXT and DESIGN.md paths); you decide as reviewer of record (`gate-convergence`). Its "check the seams with the user" step is one FYI to Bernardo listing the seams: proceed unless answered. A seam no ADR justifies is an unasked grill question: open a room, never guess. Under Implementation Decisions, each new module names the recipe rule IDs it follows (`follows LAY-1, XC-8`). A rule ID is a stable name, like a glossary term. It is never a file path, and the recipe owns where the files go. Keep `follows` lowercase, mid-sentence.

### 5. to-tickets

Read and follow to-tickets' SKILL.md. Helpers draft the breakdown; you decide. An Explore helper builds the OWNERSHIP MAP (every path per ticket, including barrels, lockfiles, generated files, migrations). Its "iterate until the user approves" step is one FYI listing tickets and edges: proceed unless answered. Persist tickets per the tracker config; with none, one markdown file per ticket, `.scratch/<feature>/issues/<NN>-<slug>.md` (vendored `setup-matt-pocock-skills/issue-tracker-local.md`). A build ticket in scope gets `**Follows:** <rule IDs>` under `**Size:**`, and `**New module:** yes` when it creates one. IDs only, never a path or an exemplar's location. The lane brief carries those. A contract ticket is Foundation (matt-team-loop §2); a supersede's goes to its own PR first (matt-team-loop).

### 6. Implement

Invoke `matt-team-loop` whatever the ticket graph; every lane reports to you. A GROUP is a maximal set of tickets connected by shared Foundation files; with two or more, each keeps a private Foundation ticket and matt-team-loop stages them (its §2). It runs autonomously to a green integration branch (ADR 0014). `--plan-only` stops here, once the loop wrote its stage map.

### 7. The single approval

Push the integration branch; open a REAL pull request (not a draft) against the repo's configured base branch (`dev`, `main`, per repo law; never assume `main`), its body the hand-back: head SHA, ticket table with merged SHAs, final sweep result, ADRs added, carry-forwards, the LEDGER line, `- new check C<n> for <rule ID>: first ledger <k>` per new check, `contract PR: <url>` with a supersede. Send Pushover with the PR URL. Bernardo's only act is merging it.

## Notifications

ntfy (quiet): a room waiting for you, with its Board link; a stage merged. Pushover (urgent): the PR or a contract PR is open; a hard stop. Nothing else.
