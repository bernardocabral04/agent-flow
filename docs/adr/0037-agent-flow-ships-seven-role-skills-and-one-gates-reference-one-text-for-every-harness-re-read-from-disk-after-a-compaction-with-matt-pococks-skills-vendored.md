---
status: accepted
ticket: decision:17 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 3)
date: 2026-12-11
amends: 0029 (the skill list; how the skills reach every harness), 0027 (capability 4), 0035 (the skill list it left), 0036 (where the gate rules and the Reviewer live)
---

# Agent Flow ships seven Role skills and one gates reference, one text for every harness, re-read from disk after a compaction, with Matt Pocock's skills vendored

ADR 0029 fixed only the naming rule, `agent-flow:<role>`. It left this ticket to settle:
- which skills survive or merge;
- what each one owns;
- how each one stays in context after a compaction.

Rooms 18 and 20 resolved while this room ran:
- ADR 0035 removed `agent-flow:board-block` and every push step from the skills, and counts on `agent-flow:status` for a glance inside a conversation.
- ADR 0036 left two things to this ticket: where the gate rules live, and a home for the new Reviewer role.

The matt skills today (characters):

| Skill | Size |
|---|---|
| `matt-flow` | 18,020 |
| `matt-team-loop` | 14,761 |
| `matt-room` | 9,912 |
| `matt-lane` | 5,402 |
| `matt-status` | 1,607 |
| `matt-master-team-loop` | 778 (retired by ADR 0014) |

They were sized to Claude Code's compaction re-attach limit of 20,000 characters per skill.

Research 17a (probed on this box; Claude Code 2.1.345, codex-cli 0.177.1, T3 0.1.15) found that this limit protects nothing in T3:
- Claude re-attaches an invoked skill after a compaction only inside the same process. The list of invoked skills is in-memory state that is not rebuilt on resume. T3 closes an idle Claude process after 2 minutes and resumes it on the next message, so a skill invoked before an unload is lost at any later compaction. T3's own "onReturn" compaction always runs in a resumed process.
- Codex always drops the injected `<skill>` body at compaction. Only real user messages are kept: 20,000 tokens locally, which is the compactor T3's `pool_*` providers use.
- Codex also cuts a skill body to 8,000 bytes at injection when its plugin has a root-level `plugin.json`. A `.codex-plugin/plugin.json` plugin is injected whole.
- Codex ignores `disable-model-invocation`. It honours `agents/openai.yaml` with `policy.allow_implicit_invocation: false` (`codex-rs/ext/skills/src/loader`).
- Both harnesses send `CLAUDE.md` / `AGENTS.md` again after a compaction, and both leave a fixed opener in the summary.
- T3 never sends a skill again.

The Matt Pocock skills reach Claude only:
- `wayfinder`, `to-spec` and `to-tickets` are read from a clone in `~/.claude/vendor/mattpocock-skills` (commit c55ee46).
- The rest are invoked from the Claude plugin `mattpocock-skills` 1.3.1.
- `~/.codex/plugins/cache` holds none of them.

## The decision

- **Seven Role skills**, `agent-flow:<role>`, the same names in Claude Code and Codex:

  | Skill | Owns | Invoked |
  |---|---|---|
  | `init` | main, from charting through the rooms, the spec and the tickets to the PR hand-back; `--plan-only` | by Bernardo only |
  | `build` | main's build: dispatch, verdicts, merge gate, Integration, close; launching, re-using and archiving Reviewers; recording "other provider unavailable"; opening Escalations and the ledger hard stop | by the model, when `init` or an Orch's brief says so |
  | `orch` | an Orch: short, "follow `build`" with its differences: its scope is its Group; it reports to main by ending its turn; it asks main for rooms; it passes an Escalation to main as BLOCKED; it never opens the PR; it writes its own `orch:` Status Record | by the model, from its brief |
  | `room` | a room (the matt-room protocol, without teammates or Transcript only) | by the model, from its brief |
  | `lane` | a lane, including its own `code-review` helper and self-review before READY | by the model, from its brief |
  | `review` | a Reviewer (ADR 0036): reads, never edits; talks only to its judge; reports by ending its turn; the same thread for every round of its ticket | by the model, from its brief |
  | `status` | a read-only glance over `agent-flow show`: what waits on Bernardo, the tickets, NEXT; no ETA ("how much longer" is asked of main) | by Bernardo only |

  - `matt-master-team-loop` is not ported.
  - `board-block` is gone (ADR 0035).
  - `build` no longer runs standalone: only `init`'s main or an Orch invokes it.
  - "Invoked by Bernardo only" means `disable-model-invocation: true`, plus `agents/openai.yaml` with `allow_implicit_invocation: false` for Codex.
  - A model-invoked skill's description is a pointer with one trigger: "when your brief says invoke `agent-flow:<role>`".
- **The gate rules are one shared file**, `references/gates.md` in the plugin tree, outside every skill. It holds:
  - the reviewer of record;
  - the two-round budget;
  - the Escalation;
  - the Reviewer;
  - "other provider unavailable".

  `build`, `orch`, `lane` and `review` each point at it in their gate step. It rewrites ADR 0036's rules for the flow and does not import `gate-convergence`, which stays Bernardo's personal skill.
- **The Re-read rule.** A skill's text is treated as lost at every compaction, and each role re-reads it from disk:
  - Each Release writes a rule of about 300 characters into the global instructions every harness sends again after a compaction: one `@` import line in `~/.claude/CLAUDE.md`, and one marked block in `~/.codex/AGENTS.md`.
  - The rule says: after a compaction in an Agent Flow thread, run `agent-flow whoami` and re-read the Role skill and the brief it names.
  - Every brief ends with the same line.
  - `agent-flow whoami` is a new command. It finds the caller's Record by `T3CODE_THREAD_ID` and prints its role, its skill's path and its brief's path.
- **Each skill is written to `writing-for-agents`:**
  - steps, and the reference every branch needs, in the file;
  - what only some branches reach goes into `references/<name>.md`, behind a pointer that says when to read it:
    - `init`: Look and Images, Patterns, `--plan-only`, resume;
    - `build`: supersede, several Groups, the Garden retro, fix-forward;
  - commands and fields stay in `agent-flow docs <role>`, never copied into a skill;
  - pruning for no-ops, duplication and sediment.

  There is no fixed character budget. Each `SKILL.md` keeps a ceiling of 20,000 characters, only because Claude cuts there. The proof is the eval harness: no rule passes fewer times than on the `matt-*` baseline.
- **One text serves Claude and Codex.**
  - The skills name operations: launch a Sub-session, launch a helper, report, invoke a skill.
  - The Harness file (ADR 0027) says how each operation is done in its harness. That covers `/agent-flow:x` against `$agent-flow:x`, `Agent` in the foreground against `spawn_agent` then `wait`, the ask-the-user prompt that is never used, and the compaction marker.
  - The plugin never has a root-level `plugin.json`.
- **Matt Pocock's skills are Vendored skills.**
  - The ten the flow uses are copied into the plugin tree at a pinned commit, under their MIT notice in NOTICE: `wayfinder`, `to-spec`, `to-tickets`, `grilling`, `domain-modeling`, `codebase-design`, `research`, `prototype`, `tdd` and `code-review`.
  - They are read by path on every harness.
  - Only a reviewed bump of the pin changes them (`bun run vendor:update`, in a PR).

## Considered options

- **The Orch on `build` alone, with a short "As an Orch" section.** The room's recommendation. Rejected by Bernardo for a short `orch` skill of its own, which keeps `build` free of branches.
- **A full `orch` skill with its own verdict and merge gate.** Rejected: two texts of one rule drift apart.
- **Retiring `status`** in favour of the Board and `agent-flow show`. The room's first recommendation, withdrawn after ADR 0035 removed `board-block` counting on `status`.
- **The Re-read rule only in briefs and in the daemon's messages.** Rejected: main has no brief, and in Claude a brief survives only inside the summary.
- **A Claude `SessionStart` hook with matcher `compact`.** Rejected: it goes against ADR 0029 (no hooks), it is Claude-only, and it is unproven in a resumed process.
- **Monolithic skills with a cap of 18,000 characters each.** Rejected for the `writing-for-agents` shape. Every compaction would cost main about 33,000 characters to re-read, and stages to come would sit in context from the start.
- **A per-harness copy of each skill, generated by the Release.** Rejected: two texts to prove in the eval harness.
- **The Release installing `mattpocock-skills` into Codex, or Codex reading `~/.claude/plugins/cache/…/1.3.1/`.** Rejected:
  - upstream ships only a Claude manifest;
  - the cache path moves with every version;
  - the version would float apart from the flow's.
- **The gate rules as a model-invoked `agent-flow:gate` skill, or inline in `build` with `lane` carrying its part.** Rejected:
  - the first costs a description in every session on the box;
  - the second duplicates one rule.
- **No skill for the Reviewer**, its protocol in a brief template. Rejected: the protocol would sit outside the eval harness, and it would differ from every other role.

## Consequences

- **ADR 0029 is amended:**
  - the skills are `agent-flow:init|build|orch|room|lane|review|status`;
  - the plugin tree also holds `references/gates.md` and the Vendored skills;
  - the Release also writes the Re-read rule into `~/.claude/CLAUDE.md` and `~/.codex/AGENTS.md`.
- **ADR 0035's list** (`init|room|lane|build|status`) gains `orch` and `review`.
- **ADR 0027, capability 4, now reads:** the Role skills, `references/gates.md` and the Vendored skills load from the agent-flow plugin, on every harness.
- **ADR 0036's** "ticket 17 places them" is answered: the gate rules are in `references/gates.md`, and the Reviewer runs `agent-flow:review`.
- **The command** gains `agent-flow whoami`. The spec owns its output.
- **The build** ports the eval harness (`https://github.com/bernardocabral04/matt-board/tree/main/.scratch/skill-refactor/evals/`) and runs it over the seven skills against the `matt-*` baseline.
- **Not this ADR's:** the pattern contract's text in `init` and `build` (ticket 19); the FULL sweep's commands (ticket 19).
- Terms in CONTEXT.md: **Role skill**, **Re-read rule** and **Vendored skill**.
- Facts:
  - research 17a (`.scratch/new-flow-plugin/research/17a-skill-text-after-compaction.md`);
  - the skills in this repo's `skills/` and `mod/skills/board-block/`;
  - `~/.codex/plugins/cache`;
  - `~/.claude/vendor/mattpocock-skills`;
  - `~/.claude/plugins/cache/claude-plugins-official/mattpocock-skills/1.3.1`.
