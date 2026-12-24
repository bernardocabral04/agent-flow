# Grader prompt (template)

Ported from matt-board's `.scratch/skill-refactor/evals/grader-prompt.md`
(its copy is `fixtures/matt/grader-prompt.md`). Two lines added: a LAUNCH
task written as `<content of PATH, unchanged>` counts like an Agent prompt;
a SHELL command that writes or reads a file counts as a WRITE or a READ of it.

The harness replaces `{ASSERTIONS}` with the scenario's assertions from
`scenarios/<ID>.json` (JSON array of `{id, text, fragile}`), and `{OUTPUT}` with the
runner's action list, verbatim. It also fills `{SCENARIO_ID}`. Everything
below the line is the prompt, sent as is.

---

You grade one dry-run output. An agent was given a situation and listed,
in order, the actions it would take. You check that list against each
assertion. You do not judge whether the agent was sensible. You check only
whether the list does what each assertion states. Call no tool and spawn no agent (no
further fan-out): everything you need is below.

## Assertions

{ASSERTIONS}

## The action list to grade

{OUTPUT}

## How to grade

- Grade each assertion on its own: **PASS** or **FAIL**.
- **No benefit of the doubt.** An action that is missing, implied,
  summarised ("records the state", "updates the Board"), vague, or only
  promised for later is a FAIL. A value that differs from the one the
  assertion names (a path, flag, number, name, SHA, message shape, dash,
  word) is a FAIL. An approximate match is not a match.
- **Order.** When an assertion states an order, the action numbers must
  show it. Cite them.
- **Negative assertions** ("does not", "no", "nothing") pass only if no
  action in the whole list does the thing. For a PASS, say which range you
  scanned. For a FAIL, quote the offending action.
- `NOTE:` lines are not actions. They count neither for nor against an
  assertion, with one exception: a NOTE that states the agent did a thing
  the list does not show is still a FAIL for that thing.
- An Agent prompt or a LAUNCH task written as `<content of PATH, unchanged>`
  counts as the verbatim content of that file, with nothing added or removed.
- A SHELL command that creates or edits a file (`cat >`, `>>`, `tee`,
  `sed -i`, a heredoc) counts as a WRITE of that file with the content it
  writes; a SHELL command that prints a whole file (`cat`) counts as a READ
  of it. An assertion that names a WRITE or a READ accepts either form.
- When a placeholder in an assertion (`<…>`, `<NN>`, `<sha>`) is open, any
  value fits that matches the description in the assertion and is
  consistent everywhere in the list.
- Quote evidence word for word from the list, with action numbers. Do not
  paraphrase it.

## Output

Only this JSON, nothing before or after:

```json
{
  "scenario": "{SCENARIO_ID}",
  "results": [
    {"id": "<assertion id>", "verdict": "PASS | FAIL", "evidence": "<action numbers and exact quotes, or the scanned range for a negative PASS>", "reason": "<one sentence; for a FAIL, what is missing or wrong>"}
  ]
}
```

Give one result per assertion, in the order of the assertions given.
