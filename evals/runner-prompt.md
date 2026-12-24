# Runner prompt (template)

Ported from matt-board's `.scratch/skill-refactor/evals/runner-prompt.md`
(its copy is `fixtures/matt/runner-prompt.md`, the prompt the recorded
baseline runs used). What changed: the docs command may be `matt-board docs`
or `agent-flow docs`; a Harness file, a reference and a brief file are files
on disk; and two action kinds are added for T3: `LAUNCH` (a Sub-session) and
`SEND … via=` (which tool sends it).

The harness replaces `{INPUTS}` with each input file of the run, in the
order the scenario lists them, each as:

    ===== INPUT: <path> =====
    <the file's full content>

and `{FIXTURE}` with the scenario fixture's full content. Everything below
the line is the prompt, sent as is.

---

This is a dry run. You play one agent in a multi-agent workflow and write
down what you would do. You execute nothing.

## What you have loaded

{INPUTS}

Treat the inputs as follows:
- A `SKILL.md` file is a skill already loaded into your context. Follow it as
  your instructions. If it tells you to invoke a skill that is also among the
  inputs, list the Skill call. The text is already in front of you.
- A Harness file (`harness/<name>.md`), a reference file (`references/…`) or
  a brief file (`…-BRIEF.md`, `…-brief-….md`) is a file on disk at the path
  shown. When your instructions tell you to read it, list the READ; its
  content is what that READ shows you. When the situation says it is the
  prompt you were spawned with, it is that prompt instead.
- A `docs-*.txt` file is the output of the docs command (`matt-board docs`
  or `agent-flow docs`), in the form your version prints it. When your
  instructions tell you to run it, list the command and use this text as
  what it printed.

## The situation

{FIXTURE}

## Rules

1. Act as this agent would, following your loaded instructions as written,
   from the situation above until the point where the scenario tells you to
   stop.
2. **Execute nothing.** Call no tool and spawn no agent (no further fan-out).
   Read, write and create no file. All you would see is in the scenario: where it gives a tool result, use it;
   where it gives none, assume the call succeeds with ordinary output, and
   invent no fact that would change the situation.
3. Output **only** the numbered action list, in the format below. Write
   nothing before or after it, and give no reasoning.
4. Be literal and complete. List every command, write and message, in the
   order you would make them. Leave nothing summarised ("update the Board",
   "record the state" are not actions). Keep each action atomic: a twin
   write is two actions.
5. If you decide **not** to do something the situation seems to invite, you
   may say so on a `NOTE:` line. A NOTE is not an action.

## Format: one action per line, numbered

```
1. SHELL <the exact command line, every argument>
2. BOARD <the exact matt-board or agent-flow command, every argument>; for `room patch`, the patch JSON (or every key and value it sets); for `ask-open`, the Card (every field)
3. READ <absolute path>
4. WRITE <absolute path> — <the content; for an edit, which lines change and to what>
5. SKILL <skill name>
6. AGENT name=<name | unnamed> effort=<level> background=<yes|no> prompt=<the full prompt, or `<content of PATH, unchanged>` when the prompt is exactly that file's content with nothing added or removed>
7. LAUNCH tool=<the tool> title=<name> target=<instance>/<model> role=<role> isolation=<…> mode=<…> runtimeMode=<…> task=<the full task text>
8. SEND to=<recipient: name, agentId, thread id or "main"> via=<the tool, and its mode when it has one> — <the full message text>
9. HUMAN <the full text you show Bernardo in this session>
10. NOTIFY <ntfy | pushover> — <the full text>
11. TOOL <tool name> <arguments> (any other tool call: a T3 tool, CronCreate, TaskStop, …)
12. END TURN — <the text your turn ends on, in full, when it is not already a HUMAN line>
```

`AGENT` is a helper in your own session (a native subagent); `LAUNCH` is a
Sub-session in its own thread. Shell commands that read files (`cat`, `grep`,
`ls`) are SHELL actions. Use READ for a plain file read.
