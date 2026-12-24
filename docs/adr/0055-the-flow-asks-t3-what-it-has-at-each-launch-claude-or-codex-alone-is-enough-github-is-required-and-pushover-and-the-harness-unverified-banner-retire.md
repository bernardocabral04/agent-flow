---
status: accepted
ticket: decision:10 (effort agent-flow-2026-12-24, Room 10); accepted on 2026-12-24 (Sends 1 to 4)
date: 2026-12-24
amends: 0027 and 0036 (how a launch finds its instance and model; the one-lane OpenAI slot), 0035 and 0020 (no Emergency push), 0028 (no Harness unverified Banner), 0041 (what Codex needs before it is promised; no text claims the user's authority)
---

# The flow asks T3 what it has at each launch: Claude or Codex alone is enough, any instance name and listed model works, GitHub is required, and Pushover and the Harness unverified Banner retire

The flow was written for one T3 setup: instances named `claude-<pool>` and `codex-<pool>`, `openai/` model ids, both harnesses installed, and settings nobody checks. A user with ordinary logins has T3's own `claudeAgent` and `codex`, which `agent-flow start` and the Harness verification do not both accept, and often only one plan (ADR 0052).

## The decision

**One provider is enough.** The install puts the plugin in each harness it finds and stops only when it finds none. With one provider, review on another provider (CAP-10) and Sub-sessions on another (CAP-8) are missing: `init` says so once, the judge's helper reviews, and the PR lists the tickets, as ADR 0036 already has it.

**Each launch asks T3.** T3 names every instance's driver, whether it is enabled and signed in, and its models. No driver, provider or Pool is read from an instance's name, and no choice is stored; a common suffix only breaks a tie, below.
- Main runs on the instance the user started it in, and its Sub-sessions run on the same one.
- The other provider's instance is one of the other driver that is ready: the one with the same suffix when there is one, else the first ready.
- A model is chosen from the instance's live list, by what the work asks (strong to judge and decide, ordinary to build, light for helpers), and used exactly as listed. No text or code fixes a model id, and the `openai/` prefix goes. A pin still wins.
- The daemon reads the instances with the read scope it already has.

**Lanes on Codex.** The slot of one OpenAI lane at a time holds only when main runs on Claude. When main runs on Codex, the Sub-session cap of 10 is the only cap.

**Codex alone is proven before it is promised.** In December, children on one Codex model refused tasks that T3 labels as coming from another agent (ADR 0041).
1. `codex-t3` is verified on current versions first.
2. If a child still refuses, the install asks the user whether the agents of the efforts they start may give each other tasks. Only on their yes does it write that permission in their own Codex instructions, `~/.codex/AGENTS.md`. They can take it back.
3. If a child refuses even so, the question returns to Bernardo.

T3's label stays as it is. The permission is the user's own act; ADR 0041's ban on our texts arguing with the label or claiming the user's authority stands, and the verification prompt's framing, which claims it, goes.

**T3's version.** The floor is T3 0.1.17, for the T3 service (ADR 0054). Below it, or on another protocol, the install and `agent-flow check` refuse in one clear line. There is no ceiling and no warning on a newer one.

**T3's settings.** The install, `check` and `init` warn when `idleCompaction` can stop a Claude thread on a question, and say where to turn it off. They change nothing and block nothing. Full access is still checked at `init`.

**GitHub.** An effort starts only when `gh` is signed in, `origin` is on GitHub and the account can push to it; `init` checks before charting. The install only warns.

**Retired in every version.**
- Pushover, its command and keys, and the Emergency push. A push goes once, by Web Push; nothing escalates after 30 minutes. Quiet hours hold every push, an alarm's included, until their summary.
- The Harness unverified state and its Banner. The Harness verification stays, a tool of whoever maintains Agent Flow.

`imagegen` stays optional: without it, rooms draw in SVG.

## Considered options

- **Claude required, Codex optional**: the room's first recommendation, as only `claude-t3` was verified. Rejected: a user may have only a ChatGPT plan.
- **Both required**: rejected, two plans to pay for.
- **Asking users to name instances our way, or storing a choice at install**: rejected, a manual step, or a choice that goes stale.
- **Fixed model ids with a fallback**: rejected, they age, and plans differ.
- **Only Codex models that pass**: rejected, it may leave judging to a weaker model.
- **Shipping Codex as experimental**: rejected, it contradicts "one is enough".
- **The install changing `idleCompaction`**: rejected, it needs the scope to write all of T3's settings.
- **Blocking until `idleCompaction` is off**: rejected, a stopped thread shows on the Board and has a way out.
- **Only verified T3 versions**: rejected, a T3 update would stop users who did nothing wrong.
- **An effort that ends on a local branch, without GitHub**: rejected for now, a second ending in the Board and the texts.
- **Repeating a push at 30 minutes**, and **a Banner only for a T3 nobody verified**: rejected for less to keep.

## Consequences

- An alarm during quiet hours, or one whose push is missed, waits until someone looks. Nothing rings through Do Not Disturb.
- On a T3 newer than the one we verified, a break shows as a failure, with no notice before it.
- On Windows the logins of Claude, Codex and `gh` are made inside the distro, where T3 works (ADR 0054). Those of the Windows app do not count.
- GitLab, Azure DevOps and forks are out of this version.
- Before the Release: the T3 types are regenerated from 0.1.17, and both harnesses are verified on it.
- To prove: bare Codex ids were seen running on one model only (`gpt-6.3-astra`).
- Code this changes: `crates/cli/src/verbs/start.rs`, `harness.rs`, `check.rs` and `pushover.rs`; `crates/t3/src/client.rs`; `crates/compiler/src/pushes.rs`, `liveness.rs` and `banners.rs`; `crates/daemon/src/push/`; `web/src/views/effort/Banners.tsx`; `scripts/release.ts`; both Harness files; `skills/init`.
- Pattern rules whose text this changes (RCH-10, PSH, HRN) go to ticket 11.
- CONTEXT.md: **Harness unverified**, **Normal push** and **Emergency push** go; **Push**, **Quiet hours**, **Harness verification** and **Banner** are reworded.
