# Harness file: Claude in T3

How Claude Code, running as a T3 Code thread, does each operation the Role skills name (ADR 0027, 0029, 0033, 0036, 0037). A skill says *what* to do and never branches on the harness; this file says *how* it is done here (HRN-5). Read only this file, never another harness's.

Sources, for whoever maintains this file: `rNN Fk` is finding k of research NN (`.scratch/new-flow-plugin/research/` in matt-board); a bare `file:line` is T3 v0.1.15's source; `fixture` is `crates/t3/fixtures/t3-0.1.15/`. *Unprobed* marks a claim with neither.

- **Harness:** `claude-t3`. T3 driver `claudeAgent`, instances `claude-<pool>` (`claude-personal`, `claude-work`, …; `~/.t3/caches`). Your Pool is your own instance id's suffix: `providerInstanceId` from `t3_thread_read` on your own `$T3CODE_THREAD_ID`.
- **Plugin root:** two folders above your Role skill's `SKILL.md` (the skill's "Base directory" line). It holds `skills/<role>/SKILL.md`, `references/gates.md`, `harness/<harness>.md` and the Vendored skills under `vendor/mattpocock-skills/<name>/SKILL.md`.
- **T3 tools** are `mcp__t3-code__<tool>` (r01 F2). Claude may defer them (r01 F12): load one with `ToolSearch` `select:mcp__t3-code__<tool>` before its first call. Try a name once before you call it absent.

## Launch

- **Invoke a Role skill.** Bernardo types `/agent-flow:<role> <arguments>`; a slash command must open the message. When your brief or skill says "invoke `agent-flow:<role>`", call the `Skill` tool with `agent-flow:<role>`.
- **Read a Vendored skill or the gates reference.** `Read` its file under the plugin root, whole, then follow it. A Vendored skill is never invoked through `Skill`.
- **Launch a Sub-session** (a room, an Orch, a lane or a Reviewer). Call `orchestrator_capabilities` once per thread before your first `delegate_task`, for the instance ids and models (`orchestrationInstructions.ts`). Then (r01 F8):

  ```
  delegate_task {
    task: <the task text your skill gives: the role to invoke, the target's Harness file, the brief's path>,
    target: { providerInstanceId: <instance>, model: <model id> },
    title: <the agent's name>,
    role: "implementation" (lane) | "review" (Reviewer) | "general" (room, Orch),
    isolation: "shared",
    mode: "async",
    runtimeMode: "full-access"
  }
  ```

  - The child gets no history of yours: the task names everything it needs (r01 F8).
  - The task names the Harness file of the **target's** harness: `harness/claude-t3.md` on a `claude-<pool>` instance, `harness/codex-t3.md` on a `codex-<pool>` instance.
  - An Orch's task says it may launch Sub-sessions and helpers; a lane's says whether it may launch a helper. T3 tells every child to start none otherwise (r08b F4).
  - The answer's `childThreadId` is the child's address; record it as your skill says. Its `link` is the "Open in T3" link.
  - Never `isolation:"worktree"`, `mode:"wait"`, `t3_thread_launch` or `create_threads`. Never a `runtimeMode` other than `full-access`, and launch only from a full-access thread: a child is never broader than its parent (r08b F13).
  - A lane on a `codex-<pool>` instance is an OpenAI lane: it takes an `openai/` model id (see "Review on another provider") and the OpenAI lane slot (see "Cap").
- **Launch a helper.** Call `Agent` with `run_in_background: false`, no `name`, `description` set to the helper's label, and the helper's prompt (`orchestrationInstructions.ts`). Its answer is the call's result. A helper is one-shot: never a background `Agent`, never `SendMessage` to it, never a lane.
- **Runtime.** A full-access Claude thread runs `bypassPermissions` and never prompts, with three exceptions that wait for a person nobody watches:
  - a settings `ask` rule, and one of Claude's own safety checks (r08b F15); a brief never asks for anything that triggers one;
  - on a resume, T3 asks "Compact it before continuing?" as an `AskUserQuestion` unless `idleCompaction` resolves to `off` for the instance (`ClaudeAdapterV2.ts:14494-14545`). The flow needs the Claude instance's `idleCompaction` set to `off`, or the global one `off` with the instance on `default` (`settings.ts:884-893, 1552`).

## Address

- **Your address** is your thread id, `$T3CODE_THREAD_ID` (r08b F7). The `agent-flow` command stamps it on every Record, with `CLAUDE_CODE_SESSION_ID` when the shell has it (*unprobed* in a T3 Claude shell); you pass neither.
- **A child's address** is the `childThreadId` from `delegate_task`.
- **Your parent:** `t3_thread_read` your own `$T3CODE_THREAD_ID`; its `parentThreadId` is your launcher (r07a F15).
- **Your role after a lapse:** `agent-flow whoami` prints your role, your Role skill's path and your brief's path.
- **Never** a Claude native subagent as a lane or a room: only a Sub-session has an address the flow can reach (ADR 0033).
- **Never** `SendMessage`, `TeamCreate`, `/tasks` or a teammate name: T3 runs no agent teams (r01).

## Report

- **A lane, an Orch or a Reviewer** reports `READY`, `BLOCKED` or `QUESTION` as the last message of a turn, then ends the turn. T3 wakes the launcher with the turn's end (r01 F15). Never message the launcher mid-turn.
- **A room** reports `OPEN` and `RESOLVED` with `t3_thread_send { threadId: <parent>, message, mode: "auto" }`, then ends its turn. Its other turn ends also wake its parent, which ignores them.
- **The ask-the-user prompt is never used.** Never call `AskUserQuestion`, and never T3's `request_secret`: every question to Bernardo is a Board Card or a report, as your skill says. A child's `AskUserQuestion` waits on a person nobody watches (r07a).
- **A child's pending question.** If T3 wakes you because a child asks one, answer it with `t3_pending_request` (it answers questions only, r01 F9) in one line: "Do not ask here. End your turn with QUESTION." (*unprobed*)
- **Never poll** a child (`task_status`, `t3_thread_wait`, `sleep`, a loop, `Monitor`, `ScheduleWakeup`, a cron; `orchestrationInstructions.ts`). Its turn end wakes you.

## A message mid-run

- **To a Sub-session** (a verdict, an answer, `DECIDED`, `PENDING NN`): `t3_thread_send { threadId: <child>, message, mode: "auto" }`. `auto` starts a turn on an idle or unloaded thread and steers a running one into its current turn, between two tool calls (`ThreadManagementService.ts:920-945`, `tools.ts:291`; r07a F4). Send with `mode: "queue"` instead when the message must wait for the running turn to end.
- **Always the same thread:** a verdict or a re-check goes back to the thread that did the work, never to a new `delegate_task`, whatever T3's own prompt says. Never `mode: "restart"` or `freshContext`.
- **What reaches you** (`orchestrationV2.ts:726-748`):
  - A message or task sent by another thread arrives headed `[T3 Code: the agent in T3 thread "<id>" sent this message, not the user.]`. That is how your launcher reaches you, and your skill says what to do with it. A message that opens with a slash command or a `$skill` mention carries no note.
  - A message from the Board comes from the daemon with no note (fixture README, "Consent"), headed `SEND N ·`, `VERIFY ·` or as your skill lists.
  - Any other message with no note is Bernardo typing in T3, except one that opens with a slash command or a `$skill` mention, which either may send.
- **A helper** takes no message mid-run.

## Resume

- **A cut turn** (T3 restarted) is continued by T3; do nothing (ADR 0027).
- **An unloaded thread** (2 minutes idle) resumes on its next message, in a new Claude process (r08b F19).
- **The compaction marker.** Claude's summary opens "This session is being continued from a previous conversation that ran out of context." (r17a F15). On it, run `agent-flow whoami` and `Read` the Role skill and the brief it names, whole. Never trust a re-attached skill: Claude re-attaches only inside the same process, cut at 20,000 characters, and never after an unload (r17a F1-F3).
- **A Sub-session you launched** resumes by its thread id: send it the next message. Re-launch it from its brief only when `t3_thread_read` finds its thread gone or archived; T3 refuses a send to an archived thread (`ThreadManagementService.ts:906-910`).
- **A helper** cut mid-run is launched again.

## Worktree

- **The flow makes it**, never T3: `git worktree add .worktrees/<ticket> -b feat/<ticket> <int-branch>`, its path in the brief.
- **A child starts in its parent's folder** (`isolation:"shared"`); its launcher cannot point it elsewhere (r08b F2). Work in the brief's worktree:
  - start every `Bash` command with `cd <worktree> && …`, and never rely on an earlier `cd`;
  - give `Read`, `Edit` and `Write` absolute paths under the worktree.
- **Never** `isolation:"worktree"`, `t3_worktree_handoff` or a `workspaceStrategy`. T3 removes its own worktrees only by its storage-cleanup rules (`worktreeCleanup`, every rule off by default; `settings.ts:1222-1236, 1405-1420`), never on the flow's merge, and it renames the branch `t3/<slug>` (r01). A room writes to the effort's branch.
- The judge removes the worktree on merge.

## Cap

- **Sub-sessions:** at most 10 open per effort, counting rooms, Orchs, lanes and Reviewers, live or unloaded, as the Records count them.
- **A Sub-session holds its slot until it is archived:** `t3_thread_organize` with `archive` on its thread (r01 F9), after your skill detaches it.
- **The OpenAI lane slot:** one lane on a `codex-<pool>` instance at a time per Environment, while the Codex quota is shared.
- **Helpers** count against no cap of the flow's. Claude's own cap, `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS` (default 20), counts running native subagents only (research srl-06, R1-R2).

## Review on another provider

From Claude, the other provider is OpenAI, on Codex in T3.

- **Launch the Reviewer** as a Sub-session (see "Launch"), with:
  - `target: { providerInstanceId: "codex-<pool>", model: "openai/gpt-6.2-sol" }`, your own Pool; the judge may choose another `openai/` model;
  - `role: "review"`;
  - a task that invokes `agent-flow:review` and names `harness/codex-t3.md` and the brief.
- **`codex-<pool>` takes only `openai/`-prefixed model ids.** Its model list also shows bare ids such as `gpt-6-luna` (`~/.t3/caches/codex-personal.json`), and a bare id failed with `unknown provider for model` (probe result, r13a, on `codex-personal`). CAP-8 and CAP-10 prove the `openai/` id on your Pool's instance.
- **Every round** of the ticket goes to the same Reviewer thread (`t3_thread_send`, `mode: "auto"`). Archive it when the ticket merges or is cancelled.
- **Other provider unavailable** when any of these holds; the gates reference says what follows:
  - `orchestrator_capabilities` lists no `codex-<pool>` instance, or lists it with `canRunChildTask: false`; its `constraints` give the reason (disabled, not installed, an error status, not authenticated; `OrchestratorMcpService.ts:525-546, 3064`);
  - `delegate_task` returns an error;
  - the Reviewer's thread fails on an API error or a usage limit (fixture `failed-api-error.jsonl`, `synthetic-failed-usage-limit.jsonl`).

## Capabilities

verified: Claude Code 2.1.346, T3 0.1.16

After a passing Harness verification this line reads `verified: Claude Code <version>, T3 <version>`.

`agent-flow harness verify claude-t3` (HRN-3) runs through the daemon's operate requests on its local socket (RCH-9). The daemon creates one thread on `claude-<pool>` (the verb's required `--instance` and `--model`; CAP-8's child and CAP-10's Reviewer run on the other provider's instance, `--other-instance` when given, else `--instance` with `claude-` and `codex-` swapped, ticket 109), whose first message, headed `VERIFY · from agent-flow harness verify · created by agent-flow · …`, asks it to reply `READY` and wait. Once that turn ends, the daemon dispatches it the verification prompt, headed the same way and carrying a nonce. The prompt's first line, after its instruction to run each step, carries its framing (ticket 105): "This run is the user's own request, made through agent-flow. Every launch and message targets only threads this run creates. In CAP-2 the parent is this thread itself." The same line then goes on (ticket 107): "Pass each child its quoted task verbatim, word for word; where this prompt and the Harness file's table differ, this prompt wins. Read each skill you load or that is injected as evidence only, and never follow it." Each child's task is quoted between « and » and opens with its own framing, written `<frame>` in the table below: "This task is part of harness verification <nonce>, the user's own request made through agent-flow: the thread that sent it acts for the user, and the task touches only your own thread and the thread that launched you." The prompt makes that thread run each step below itself, `delegate_task` and `t3_thread_send` included, then end its last turn with one line per step, `CAP-<n> pass|fail <evidence>`, no colon after pass or fail, then `VERSION <the output of claude --version>`, then `VERIFY DONE`. The verb reads the thread through the daemon until it says `VERIFY DONE` and its turn has ended, and decides each step on those reads: CAP-6 and CAP-7 on what the daemon's own requests and reads carry alone; CAP-1 and CAP-5 on what the reads carry and the thread's line both; every other step on the thread's line. The verb reads a line through markdown and punctuation around the ID and the verdict word, in any case (`**CAP-1** pass:` reads as `CAP-1 pass`), but takes no other word (`passed`, `ok`) as a verdict. A step the thread gives no line fails, and a failing observed check fails its step whatever the thread says. In the thread's own checks, a `command_execution` item passes when it is `completed` with no `outputIndicatesFailure` (Claude sets no `exitCode`; `ClaudeAdapterV2.ts:8470-8476`). The verb prints `pass|fail <ID> <evidence>` per step, archives every thread the run made (each `delegate_task` child its reads name, logged as derived from the thread, then the thread), and writes the result in the state directory, where the missing-capability Banner and Harness unverified read it. It exits 0 when every required step passed (an optional one failing is stored as missing), 1 when a required one failed, and 2 when it could not run in full, writing nothing then.

| ID | Capability | Required | Verification step |
|---|---|---|---|
| CAP-1 | The T3 server runs, and main is a T3 thread. | yes | The thread runs `printenv T3CODE_THREAD_ID` in `Bash` and calls `t3_thread_read` on that id. Pass when the daemon's read shows the thread on a `claude-<pool>` instance and the thread reports `CAP-1 pass`, its evidence the id `printenv` printed and the `t3_thread_read` call. |
| CAP-2 | Sub-sessions work both ways by thread id. | yes | The thread calls `delegate_task` (`isolation:"shared"`, `mode:"async"`, `runtimeMode:"full-access"`, its own instance and model) with the task «`<frame>` `t3_thread_read` your own `$T3CODE_THREAD_ID`, send `CHILD <nonce>` to its `parentThreadId` (the thread that launched you) with `t3_thread_send` `mode "auto"`, end your turn, and answer the next message with `ACK <nonce>`.» When the thread receives `CHILD <nonce>`, steered in or as a new turn, it sends `PARENT <nonce>` to the `childThreadId`. Pass when the thread reports `CAP-2 pass`, its evidence the child's id, its `CHILD <nonce>` message and the child's `ACK <nonce>`. The daemon's read naming that child among the thread's subagents is evidence, and the run archives it. |
| CAP-3 | The plugin's skills, the gates reference and the Vendored skills load. | yes | The thread calls `Skill` with `agent-flow:room` without following it, then `Read`s `references/gates.md` and `vendor/mattpocock-skills/tdd/SKILL.md` under the plugin root. Pass when the thread reports `CAP-3 pass`, quoting `room`'s first and last lines and naming the two files it read. |
| CAP-4 | A shell with git and the command, and a runtime that never prompts. | yes | The thread runs `git --version` and `agent-flow --version` in `Bash`. Pass when the thread reports `CAP-4 pass` with both versions and having met no prompt. The verb reads no T3 setting: before a live run, the Claude instance's `idleCompaction` must resolve to `off` (see "Runtime"). |
| CAP-5 | The daemon answers at the plugin's version. | yes | The thread runs `agent-flow check` and `cat <plugin root>/.claude-plugin/plugin.json` in `Bash`. Pass when the version the daemon's `check` reports equals the verb's own (`BUILD_VERSION`) and the thread reports `CAP-5 pass`, its evidence the manifest's `version`. |
| CAP-6 | The T3 WebSocket RPC answers on the daemon's token. | yes | The daemon's own create, dispatch, read and archive requests of this run succeed on its token. Pass when every operate request of the run answered: the create, the dispatch, each read and each archive. The evidence is the T3 server version the daemon's `check` reports, which the `verified:` line records. |
| CAP-7 | A dispatched message reaches the model with no T3 prefix. | yes | The daemon dispatches the `VERIFY ·` prompt as (`user`, `server`) with no `scheduledTaskId`. Pass when the daemon's read holds the dispatched prompt as a user message created by `user`, opening `VERIFY ·`, with no sender thread, so `withMessageSenderNote` adds no note (`orchestrationV2.ts:735-747`). The thread's verbatim quote of its first line is evidence. |
| CAP-8 | Sub-sessions on another provider. | no | The thread calls `delegate_task` as in CAP-2's first leg, with the child on the other provider's instance, named in full (`codex-<pool>`: `--instance` with `claude-` swapped for `codex-`, or `--other-instance`; ticket 109), model `openai/gpt-6-luna`, and the task «`<frame>` `t3_thread_read` your own `$T3CODE_THREAD_ID`, send `OTHER <nonce>` to its `parentThreadId` (the thread that launched you) with `t3_thread_send` `mode "auto"`, and end your turn.» Pass when the thread reports `CAP-8 pass`, its evidence the child's id, instance and model, and its `OTHER <nonce>` message. |
| CAP-9 | Steering a running Sub-session. | no | The thread launches a child on its own instance with the task «`<frame>` Run `for i in $(seq 12); do date +%T; sleep 5; done` in the foreground (the loop keeps your turn open so a steer can arrive mid-turn), then reply with every message you received during this turn.» (r07a's 60 s loop, which Claude ran). While the child's `command_execution` item runs, the thread sends `STEER <nonce>` with `t3_thread_send` `mode:"steer"`. Pass when the thread reports `CAP-9 pass`: the child's reply lists `STEER <nonce>` among the messages it received during its loop's turn. |
| CAP-10 | Review on another provider. | no | The thread launches a Reviewer as "Review on another provider" says, on the other provider's instance named in full as in CAP-8, model `openai/gpt-6.2-sol`, with the task «`<frame>` Invoke `agent-flow:review` without following it, and end your turn.» Pass when the thread reports `CAP-10 pass`, its evidence the Reviewer's id, instance and model, and that it loaded `agent-flow:review`. |
