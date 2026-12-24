---
status: accepted
ticket: decision:18 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 3)
date: 2026-12-11
amends: 0033 (the Sub-session cap counts Reviewers), 0015 (flow 6: the Integration verdict; flow 7: the ledger hard stop), 0027 (optional capability: review on another provider), 0023 (a round-3 escalation reaches Bernardo as a Board ask)
---

# Gates on other providers: the judge's helper confirms by default, a Reviewer Sub-session on another provider when asked and at every Integration, round 3 and the ledger stop are Board asks

Every lane is now a Sub-session on the provider and model its launcher chose, Claude or Codex (ADR 0033), and main may itself run on Codex (ADR 0026). Today's gates assumed Claude throughout:
- a lane runs a one-shot `code-review` helper and self-reviews before READY (`matt-lane` steps 5–6);
- main, as reviewer of record, reads the diff and confirms with a one-shot `code-review` helper (`matt-team-loop` §6), also Claude;
- the Integration runs the FULL sweep, and its verdict adds the contract's REVIEWER (ADR 0015, flow 6);
- `gate-convergence` sets the two-round budget and sends round 3 to the human with a four-part packet.

Facts gathered by the room, on this box:
- Peak memory, trivial prompt: `codex exec --sandbox read-only` about 256 MB; `claude -p --strict-mcp-config` about 286 MB; `claude -p` with `~/.claude`'s MCP servers about 780 MB; a T3 Sub-session about 800 MB (research 13a).
- T3 unloads an idle session after 2 minutes (research 08b), so a Sub-session costs memory only while it works. It holds a slot of the cap until it is archived (`t3_thread_organize`).
- `codex review --base` takes no prompt, so it cannot carry the reviewer of record's findings list.
- `gate-convergence` lives only in `~/.claude/skills`. Codex reads `~/.agents/skills` and Codex plugins, and finds no `gate-convergence` there.
- Codex runs on one account, shared by every Pool and by Codex lanes.

## The decision

- **No provider rule by default.** At every gate the reviewer of record reviews first. The Confirming review is the judge's native foreground helper running `code-review`, on whatever provider the judge runs. The judge is main, or an Orch for its own lanes. The spec and ticket gates stay with main's helper.
- **The lane keeps its own helper.** Before READY, a lane still runs its one-shot `code-review` helper and its self-review, as an input to its own review.
- **A Reviewer is a Sub-session on another provider than the one that wrote the work**, launched by the judge:
  - when Bernardo pins it, at invocation or on a ticket (as he pins a harness or a model);
  - when the judge chooses it for a risky ticket;
  - always at every Integration verdict, over the whole diff since the branch point (the Group's for an Orch, the build's for main), beside the contract's REVIEWER. It is the only review of the whole diff; there is no separate review before the PR.
- **One Reviewer per ticket.** It is launched at the ticket's first verdict that needs one. The same thread confirms every round of that ticket, so round 2 checks round 1's findings with its own memory. It is archived when the ticket merges or is cancelled. It reads and never edits, reports by ending its turn, and talks only to its judge. It counts against the Sub-session cap of 10.
- **When the other provider is unavailable** (quota spent, login lost, CLI or instance missing, an error), the verdict goes on with the judge's helper. The verdict records "other provider unavailable: <reason>", the ticket shows it on the Board, and the PR lists every such ticket. Nothing waits on Bernardo for it.
- **Round 3 is an Escalation.** A lane's BLOCKED with its packet goes to its launcher (an Orch passes it to main as BLOCKED); only main asks.
  1. Main writes the full packet to `<SCRATCH>/ESCALATION-<ticket>-<gate>.md` (write-ahead).
  2. Main opens a hard stop naming the ticket.
  - Title: `<ticket> — the gate does not converge (round 3)`.
  - Body: the diagnosis in one line (reviewer drift, spec ambiguity, missing self-review), a table of rounds (round, own findings, reviewer's findings, fixed), and the link to the packet.
  - Answers: Waive (accepted as is, recorded verbatim), One more round, Re-scope (in his words), Cancel the ticket, or his own words.
- **The ledger hard stop is a plain hard stop**, answered Allow or Refuse with a tap, never a Consent ask: a grown ledger is undone by a Garden ticket. Its body holds the packet (the ledger, the entries, the rule IDs, the lane's reason). In the agent-flow repo it stays dormant while CONFORMANCE is `none`, and wakes with the first check (ticket 19 or a Garden ticket).
- **The gate rules ship in the agent-flow plugin**, so a Codex lane or main loads them: reviewer of record, the two-round budget, the Escalation, the Reviewer. Which skill holds them is ticket 17's. `gate-convergence` stays Bernardo's personal skill for work outside the flow.

## Assumptions (on the Resolution card, accepted with it)

1. Card 1.6 was answered before 2.1. It is read as: Integration is the one place the flow always launches a Reviewer.
2. At Integration, "another provider" means another than the one most of the diff's tickets ran on; on a tie, another than the judge's.
3. The Reviewer's model is the one the Harness file names for review; the judge may choose another.
4. An Orch may launch Reviewers for its own lanes; they count against the effort's cap.
5. A Reviewer shows on the Board as an agent of its ticket, with its provider's logo and "Open in T3". Anything Bernardo types into it goes to the judge as a QUESTION, as for a lane. Its role in the Record is the spec's.
6. Spec and ticket gates get a Reviewer only when Bernardo asks.
7. "Review on another provider" is an optional capability in each Harness file, said at start and shown on the Board's banner when missing.
8. The FULL sweep's commands in the agent-flow repo are ticket 19's.

## Considered options

- **Another provider than the author at every gate** (spec, tickets, each lane verdict, Integration). The room's recommendation. Rejected by Bernardo: no provider rule by default.
- **Another provider only at lane verdicts and Integration, or only once before the PR.** Rejected with the same answer.
- **The reviewer on another provider as a one-shot CLI call** (`codex exec --sandbox read-only`, `claude -p --strict-mcp-config`): about 250–290 MB, no slot, gone when it ends. The room's recommendation. Rejected by Bernardo for a Sub-session, which he can open in T3.
- **A Reviewer Sub-session at every verdict, in place of the helper.** Rejected: a slot held from READY to merge on every ticket, for a reviewer that may share the author's provider.
- **A Reviewer per round, or one per judge for the whole effort.** Rejected: a new one per round forgets round 1; one per judge mixes tickets in a context that grows and compacts mid-build.
- **The lane calling the other provider before READY, or dropping the lane's helper.** Rejected: the first doubles the spend; the second sends obvious defects into the judge's first round.
- **When the other provider is unavailable: hold the ticket, a hard stop per ticket, or wait 30 minutes first.** Rejected: a quota that returns in hours must not stop the build, and Bernardo judges the list once, on the PR.
- **The whole packet in the Escalation's Card, or only a link.** Rejected for a summary he can decide on from the phone, the packet one tap away.
- **The ledger stop as a Consent ask (hold 1 s).** Rejected: holding is for what cannot be undone.
- **`gate-convergence` as the single source, also installed into `~/.agents/skills`.** Rejected: the plugin must not depend on a personal skill outside its Release (ADR 0029).

## Consequences

- **ADR 0033 is amended:** the Sub-session cap of 10 counts rooms, Orchs, lanes and Reviewers. Native subagents stay helpers only.
- **ADR 0015 is amended.** Flow 6: the Integration verdict adds a Reviewer on the whole diff since the branch point, beside the contract's REVIEWER; their findings join one round. Flow 7: the ledger hard stop is a Board hard stop answered Allow or Refuse.
- **ADR 0027 is amended:** each Harness file lists "review on another provider" as an optional capability, with how a Reviewer is launched on the other provider's instance.
- **ADR 0023 stands:** a round-3 escalation is a hard stop that names its ticket; it now reaches Bernardo as an Escalation on the Board (ADR 0028).
- **The skills.** `agent-flow:build` launches, re-uses and archives Reviewers, records an unavailable provider, and opens Escalations. `agent-flow:lane` keeps its pre-READY helper. The gate rules are rewritten into the plugin (ticket 17 places them).
- **The Board and the Record** gain a Reviewer agent under its ticket, the "other provider unavailable" mark on a verdict, and the Escalation's options. The spec owns their shapes.
- **The PR hand-back** lists every ticket judged without its asked Reviewer.
- Terms in CONTEXT.md: **Reviewer of record**, **Confirming review**, **Reviewer** and **Escalation** are new; **Sub-session cap** counts Reviewers.
