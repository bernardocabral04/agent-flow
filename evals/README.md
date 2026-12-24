# evals: the eval harness for the Role skills

The proof of the seven Role skills (ADR 0037; spec "The eval harness"; ticket
33). A Role skill's behaviour is a model's behaviour under a text; no Seam 1
or Seam 2 test reaches it, so this harness does: no rule may pass fewer times
on the Role skills than on the `matt-*` baseline. It is outside the pattern
contract's SCOPE, like the skills it tests, and it is Python because
matt-board's harness was (carry-forward 25: ported as is).

## How a run works

A **scenario** (`scenarios/<ID>.json`) is a situation (`fixtures/<ID>.md`,
in the one world of `fixtures/WORLD.md`) and the assertions a grader checks.
For each scenario, arm and run, `harness.py`:

1. builds the runner prompt (`runner-prompt.md`): the arm's inputs (a Role
   skill, its Harness file, a reference, the docs stand-in, a brief) and the
   fixture;
2. runs it tool-less (`claude -p --tools "" --strict-mcp-config
   --system-prompt …`, or `codex exec --sandbox read-only`): the model lists
   every action it would take and executes none;
3. grades that list in a second tool-less Claude session (`grader-prompt.md`),
   PASS or FAIL per assertion, no benefit of the doubt.

| Arm | Skills | Runner | Gated |
|---|---|---|---|
| `baseline` | the `matt-*` skills | Claude | the bar |
| `new` | the Role skills, `harness/claude-t3.md` | Claude | **yes**: no rule passes fewer times than on `baseline` |
| `codex` | the Role skills, `harness/codex-t3.md` | `codex exec` | no: recorded only (the Codex gate is a carry-forward) |

**The baseline.** Every scenario's `baseline` arm runs the `matt-*` skills
(and `gate-convergence` where the scenario names it), pinned in
`fixtures/matt-skills/` as installed in `~/.claude/skills/` on 2026-12-12 and
shown to the model under those installed paths, on the same fixture, world inputs (docs stand-in, briefs) and rule
texts as `new`, twice, and records it under `recorded/baseline/`. The 15
scenarios ported from matt-board (F1–F6, R1–R4, T1–T3, L1–L2) name their
origin; their fixtures and rule texts changed with the Role skills, so
matt-board's own runs (matt-board `runs/new/`, the `matt-*` skills of
2026-11-09, `3672d0e`) are kept, byte for byte, in
`recorded/baseline-matt-board/` as history only, with the fixtures and prompts
they ran on in `fixtures/matt/`. History is shown for `retired` rules (a rule
the Role skills dropped, with its why in the scenario file) and never gated.
A rule id names one rule for good. A ported id keeps its letter only when the
new text asks the same act under the same condition in the new world's words:
a renamed command (`matt-board` → `agent-flow`), tool (an Agent call → a
LAUNCH or AGENT) or address (an agentId or name → a thread id), a path
written out, punctuation. Any added or dropped conjunct, a changed order, a
widened or narrowed scope, a required act made optional, or another act
retires it, and the new rule takes the next free letter. 54 ported ids are
retired this way; `results.md` lists each with the borderline calls.

## Commands

Every command that starts a model process runs through `heavy -L` on this machine
(at most 4 model processes at once; `--jobs` is capped at 4, one process per
job). Never `--setting-sources project` or `disableAllHooks`: they break the
Pool's auth.

```
python3 evals/harness.py check                                   # validate every scenario; no model
python3 -m unittest discover -s evals -p 'test_*.py'             # the harness's own tests; no model
heavy -L -- python3 evals/harness.py new --jobs 4                # the gated arm
heavy -L -- python3 evals/harness.py baseline --jobs 4           # the bar, same fixtures and rules
heavy -L -- python3 evals/harness.py codex --runs 1 --jobs 4     # Codex, recorded only
heavy -L -- python3 evals/chain.py [--codex]                     # init's room briefs = the room scenarios' briefs
python3 evals/harness.py report --write                          # the gate table → results-table.md
python3 evals/tokens.py                                          # runner input tokens per role
```

**Freshness.** Every arm's runs are records, committed under
`recorded/<arm>/`: each action list (`.out.md`) and its grades
(`.grade.json`). A grade's `meta` names the repo HEAD; the hash of the prompt
its run was made from (`prompt`: the rendered runner prompt, so the template,
every input, its label and the fixture, with the runner's model, flags and
system prompt); each file's own hash (`fixture`, `inputs`, to show what
changed); and per rule the hash of its text and `fragile` flag under the
grader prompt and model (`rules`). The report counts an arm only while every
one of its runs still matches:

| What changed since the grade | Its state | Running the arm again |
|---|---|---|
| nothing | `ok` | keeps it (`cached`) |
| a rule's text or `fragile` flag, `grader-prompt.md` or the grader model | `not comparable` | grades the saved list again (`regraded`) |
| the fixture, an input, its label, `runner-prompt.md` or the runner model | `stale` | runs it again |
| no grade | `not run` | runs it |

`stale`, `not comparable` and `not run`, on `new` or on `baseline`, fail the
gate like a `WORSE` rule; `report` exits 1 on any of them. Codex states are
shown, never gated. A grader error on a regrade keeps the old grades. On a
fresh run it leaves no grade file, so that run drops out of the arm's count
(the arm is counted on its other runs, e.g. 1 run instead of 2); only a
scenario with no grade file left on an arm is `not run`.

## Files

| Path | What |
|---|---|
| `harness.py`, `chain.py`, `tokens.py` | ported from matt-board's `.scratch/skill-refactor/evals/` |
| `runner-prompt.md`, `grader-prompt.md` | the two templates (ported; the runner gains `LAUNCH` and `SEND … via=`) |
| `compaction-probe.md` | matt-board's compaction probe record, ported as is |
| `scenarios/` | one JSON per scenario |
| `fixtures/` | situations, briefs, `WORLD.md`, the `docs-*.txt` stand-ins for `agent-flow docs <role>` |
| `fixtures/matt/` | matt-board's fixtures, scenarios and prompts its recorded runs ran on |
| `fixtures/matt-skills/` | the `matt-*` skills the baseline runs, pinned (shown as `~/.claude/skills/<name>/SKILL.md`) |
| `recorded/baseline/`, `recorded/new/`, `recorded/codex/` | each arm's runs: action lists (`.out.md`) and grades (`.grade.json`); `recorded/new/` and `recorded/codex/` also hold the chain check's `CHAIN-*.out.md` |
| `recorded/baseline-matt-board/` | matt-board's own runs of the ported scenarios: history, never gated |
| `results.md` | the last gate result, its findings and the Codex record |
| `results-table.md` | the per-rule table `report --write` prints |
| `test_harness.py` | the harness's own tests (no model) |

`docs-*.txt` are hand-written from the schema crate at `05b5a1f`: the
`agent-flow docs` verb did not exist when this harness was ported. It exists
now (`crates/cli/src/docs.rs`, ticket 40), and the stand-ins have drifted from
it:

- every `status` op takes `--as <writer>` (`main`, `orch:<name>`); the stand-ins have none, and T1.b and T3.l require its absence;
- `ask-open … --card <path>`: the CLI reads the Card on stdin;
- `ticket … --pin <provider>/<model>`: the CLI takes `--pin-provider <provider> --pin-model <model>`;
- `drill <code> --rows <json>`: the CLI reads the rows on stdin;
- `ask-closed … (--log <n> | --via-conversation) [--answer …]`: the CLI is `--log <n> | --conversation (--option | --text)`; N2.d and N3.f quote the old flags;
- `room create --effort … --room …`: the CLI is `room --effort <effort> --room <NN> create …`, and the op refuses a create without `--provider` and `--model` (the room brief's MODEL line now carries them); R1.a passes a create without them;
- `secret take … --to <file | ->`: `--to` is an absolute path, a file or a pipe such as `>(command)`, never stdout; N3.b passes `--to - | …`.

Replace them with `agent-flow docs main|orch|room` output, reword the rules
that quote the old forms, and run the arms again (carried forward; not yet
done).
