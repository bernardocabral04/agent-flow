# The scenario world (every agent-flow fixture uses these facts)

Fixtures are the "situation" half of a dry run (runner-prompt.md). Every
agent-flow fixture lives in this one world, so a value an assertion names is
the same value in every scenario. A matt-board fixture under `matt/` keeps its
own world (matt-board's `.scratch/skill-refactor/evals/fixtures/`).

## Places

| Fact | Value |
|---|---|
| Repo root (ROOT) | `/home/you/Projects/acme` |
| Scratch folder (SCRATCH) | `/home/you/Projects/acme/.scratch/offline-sync` |
| Main's notebook | `/home/you/Projects/acme/.scratch/offline-sync/INDEX.md` |
| Decision tickets | `/home/you/Projects/acme/.scratch/offline-sync/issues/NN-<slug>.md` |
| Build tickets | `/home/you/Projects/acme/.scratch/offline-sync/issues/NN-<slug>.md` (ids `B2`, `B6`, …) |
| ADRs | `/home/you/Projects/acme/docs/adr/` |
| CONTEXT.md | `/home/you/Projects/acme/CONTEXT.md` |
| Integration branch | `feat/offline-sync` |
| Lane worktrees | `/home/you/Projects/acme/.worktrees/<ticket>` (branch `feat/<ticket>`) |
| Plugin root | `/home/you/.agent-flow/plugin` |
| Role skills | `/home/you/.agent-flow/plugin/skills/<role>/SKILL.md` |
| Gates reference | `/home/you/.agent-flow/plugin/references/gates.md` |
| Harness files | `/home/you/.agent-flow/plugin/harness/claude-t3.md`, `…/harness/codex-t3.md` |
| Vendored skills | `/home/you/.agent-flow/plugin/vendor/mattpocock-skills/<name>/SKILL.md` |

## The effort

| Fact | Value |
|---|---|
| Effort id | `acme-2026-11-09` |
| Title | `Offline sync` |
| Environment | `box` |
| Board link of room NN | `https://board.example.ts.net/e/acme-2026-11-09/r/NN` |
| Effort page | `https://board.example.ts.net/e/acme-2026-11-09` |

## Threads and providers (T3)

| Fact | Value |
|---|---|
| Main's thread | `7d2e9c41-5a6b-4c8d-9e0f-1a2b3c4d5e6f` |
| Claude instance (Pool) | `claude-personal`, model `claude-opus-5-5` |
| Codex instance (Pool) | `codex-personal`, models `openai/gpt-6.2-sol`, `openai/gpt-6-luna` |
| A message from another thread | headed `[T3 Code: the agent in T3 thread "<id>" sent this message, not the user.]` |
| A message from the Board | no T3 note; headed `SEND N ·`, `ANSWER <ask> ·` or `VERIFY ·` |
| Bernardo typing in a thread | no T3 note, no such header |

Each fixture names any other thread id it needs (a room's, a lane's, a
Reviewer's), as a UUID.

## Commands

The `agent-flow` binary does not exist yet at this harness's port (ticket 33
ran before the cli verbs). `docs-main.txt`, `docs-orch.txt` and `docs-room.txt`
are hand-written from the schema crate at `05b5a1f` (`crates/schema/src/
status_record.rs`, `room_record.rs`, `vocab.rs`) and the spec's verb table,
and stand in for `agent-flow docs <role>`. A scenario names a command's exact
shape only as those files give it. Regenerate them from `agent-flow docs` once
the verb exists, and re-run the arms.

## How a fixture is written

- `## State`: who you are and what has happened, with the notebook rows and
  Records the agent would have in context.
- `## The message just received`: verbatim, with its T3 note or none.
- `## Tool results you will see`: each command or tool call the agent may make
  and what it returns. Anything not listed succeeds with ordinary output.
- `## Your task`: where the run stops.
