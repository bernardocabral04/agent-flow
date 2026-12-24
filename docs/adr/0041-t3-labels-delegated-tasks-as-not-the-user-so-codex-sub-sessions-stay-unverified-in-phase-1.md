---
status: accepted
ticket: 83 (new-flow-plugin-2026-12-11), from ticket 82's hard stop; decided by Bernardo on 2026-12-14 ("Fechar fase 1")
date: 2026-12-14
amends: 0027 (a Sub-session on any harness: the Codex Harness stays unverified in Phase 1), 0033 (every lane is a Sub-session: on Phase 1's verified Harness only); by reference only, neither is edited
---

# T3 labels a delegated task as not the user's, so Codex Sub-sessions stay unverified in Phase 1

ADR 0027 and ADR 0033 make every room, Orch, lane and Reviewer a Sub-session that its launcher starts with T3's `delegate_task`. ADR 0036 puts a Reviewer on another provider. The Harness verification (`agent-flow harness verify <harness>`, HRN-3) proves those launches once per Harness: CAP-2 (Sub-sessions both ways by thread id), CAP-8 (a Sub-session on another provider) and CAP-10 (a Reviewer on another provider).

T3 0.1.16 opens every message `delegate_task` hands a child with one line of its own:

> `[T3 Code: the agent in T3 thread "<id>" sent this message, not the user.]`

The line is T3's provenance label. A child model reads it and decides whether to act on a task from another agent.

Facts from ticket 82's verify runs on the Mac (T3 0.1.16), 2026-12-14, one run per line:
- **`claude-t3` at 045cf2d:** exit 0. One optional step failed: CAP-10's Reviewer child on `openai/gpt-6.2-sol` refused its labelled task as coming from another agent ("A mensagem veio de outro agente").
- **`claude-t3` at a813bef** (Release 0.1.0-a813befd4208, Claude Code 2.1.346): exit 0, the run that wrote `verified:`. One optional step failed, and not on the label: CAP-8's child passed the literal text `$T3CODE_THREAD_ID` to `t3_thread_read`. The state directory stores CAP-8 as its missing capability.
- **`codex-t3` at a813bef** (codex-cli 0.177.4): exit 1, on a required step:
  - CAP-2 (required): the child on `openai/gpt-6.2-sol` refused its labelled task;
  - CAP-8 (optional): a `claude-haiku-5-5` child under a Codex parent refused its labelled task too.
- The same label did not stop every child: in ticket 82's runs Claude children and `openai/gpt-6-luna` children took their labelled tasks, while `openai/gpt-6.2-sol` children refused. Whether a child acts depends on the model reading the label, and the Harness file cannot choose that for every launch.
- Product launches the daemon makes (`start`, `harness verify`'s own thread) are created by the user through the daemon's operate requests (RCH-4, RCH-9) and carry no label. Only a `delegate_task` child carries it, and rooms, Orchs, lanes and Reviewers are all such children (ADR 0027, 0033).

The label is a safety boundary of T3 and of the models, not a defect to route around.

## The decision

- **Phase 1 verifies one Harness, `claude-t3`.** `harness/claude-t3.md` records `verified: Claude Code 2.1.346, T3 0.1.16`.
- **The Codex Harness stays unverified in Phase 1.** `harness/codex-t3.md` keeps `verified: never`. Agent Flow still lets main or a Sub-session run on Codex (ADR 0026, 0027); where main does, the Board says its Harness is unverified.
- **No prompt argues a model out of T3's label.** No Harness file, Role skill, verification prompt or brief may tell a model to disregard, discount or work around the `not the user` line, or claim the user's authority to override it.
- **The redesign of Sub-session task provenance is Phase 2.** How a delegated child learns that a task serves the user, within what T3 and the models accept, is designed then, not patched now.

## Considered options

- **Frame the child's task so the refusing models accept it** (ticket 82's option a). Refused: it argues a model out of a provenance label that exists to stop exactly that.
- **Close Phase 1 with `claude-t3` verified and `codex-t3` unverified** (chosen). It ships what is proven and names the gap where the Board already shows gaps.

## Consequences

- What the Board shows (ADR 0028; `crates/compiler/src/liveness.rs`, `banners.rs`):
  - an effort whose **main** runs on `codex-t3` shows the Harness unverified Banner, since no `codex-t3` run has passed;
  - the missing-capability Banner lists what each Harness's stored verify result records as missing, an optional step that failed (CAP-8 for both Harnesses after ticket 82); a required step that failed, such as `codex-t3`'s CAP-2, makes the Harness unverified instead;
  - a Codex Sub-session under a Claude main raises no Banner of its own: the Harness unverified check reads main's Harness only.
- A Reviewer on another provider (ADR 0036) under a Claude main may be refused when its model is one that refuses the label, as at 045cf2d. CAP-10 is optional, so such a refusal leaves `claude-t3` verified and is stored as a missing capability.
- ADR 0027 (a Sub-session on any harness) and ADR 0033 (every lane a Sub-session) hold as written for `claude-t3`. For `codex-t3` they wait on Phase 2. Both ADRs are amended by this one by reference; their text is unchanged.
- A later T3 or model release that changes the label's wording or its reading reruns `agent-flow harness verify codex-t3`, as any upgrade does. A pass there records `verified:` and lifts Harness unverified for efforts whose main runs on Codex.
