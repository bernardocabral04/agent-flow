# Compaction probe

Ported as is from matt-board's `.scratch/skill-refactor/evals/compaction-probe.md`:
the record of the probe that measured Claude's re-attach of a skill after a
compaction (2026-11-09). Its scripts lived in that job's scratch and are not
part of the port; the method below is complete enough to run again.

What it means for the Role skills (ADR 0037, research 17a): the re-attach it
measured happens only inside one process, and T3 unloads an idle Claude after
2 minutes, so no Role skill counts on it. The **Re-read rule** replaces it:
after a compaction, `agent-flow whoami`, then re-read the Role skill and the
brief it names. Scenario **N1** (`scenarios/N1.json`) is the eval that proves
the rule's text does that on its own, with no skill text in context, on Claude
and on Codex. The 20,000-character ceiling below is still why each `SKILL.md`
stays under it.

---


Date: 2026-11-09. Claude Code 2.1.319, model claude-opus-5-5.

## Method

- A throwaway plugin (`claude --plugin-dir`) holds one user-invoked skill:
  a first line "PROBE: acknowledge only", then the `matt-flow` body
  verbatim, then a random sentinel line never typed in the session.
- One process, several turns (`claude -p --input-format stream-json`), with
  `CLAUDE_AUTOCOMPACT_PCT_OVERRIDE=3`, so auto-compaction fires on its own
  (three times per run).
- Pass = after each compaction boundary, the session transcript holds an
  `invoked_skills` attachment whose text equals the probe body, sentinel
  included.
- Scripts: `$CLAUDE_JOB_DIR/tmp/make-probe.sh` and `run-probe5.sh` (job
  scratch; the method is above in full).

## Results

| Text | Body (chars) | Re-attached after each of 3 compactions | Verdict |
|---|---|---|---|
| Baseline `matt-flow` | 26,304 | First 20,000 chars, then "[... skill content truncated for compaction; use Read on the skill path if you need the full text]". The cut falls inside stage 2's design-room brief variant | **Cut**: stages 3–7, Notifications, What still stops and Common mistakes are lost |
| New `matt-flow` | 15,524 | Whole body, sentinel included (15,463 chars of text) | **Pass** |

## What else the probe showed

- **Re-attachment happens only within one process.** Manual `/compact`
  through `claude -p --resume` (a new process each turn) re-attached
  nothing, for plugin, project, user-typed and Skill-tool invocations
  alike. A live main session is one process, so the result above is the
  one that applies to it.
- **The observed limit is 20,000 chars per skill** in this version. The
  docs state 5,000 tokens. The new text has about 4,500 chars of margin.
  The plan's 14,500 and 15,000 char caps were guesses at 3 chars per token;
  this measurement replaces them.
