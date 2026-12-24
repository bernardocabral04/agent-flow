# Supersede: a contract ticket that retires a rule

Read this when a pattern room resolved `PATTERN: supersedes <ID>`. Its contract ticket lands in its own PR against the base branch before the build's integration branch exists (ADR 0015, flow 4).

## What the ticket holds

- the new recipe row, with the next rule ID in its area;
- the retired row: Check `retired`, its Rule beginning `Superseded by <new ID>.`;
- the exemplar switch to the new shape;
- the current offenders, added to the ledger: exactly the ones the room's Resolution lists.

## How it runs

It is the build's first stage. Nothing else is dispatched while it is open.

1. **Worktree off the base head**: `git worktree add .worktrees/<ticket> -b feat/<ticket> <base branch>`. There is no integration branch yet.
2. **Dispatch and judge it** as `build` §3 and §5 say. Its ledger check runs under the contract-ticket exemption: it may add exactly the offenders the accepted Resolution lists, and nothing else.
3. **On acceptance**: `git push` its branch and open a real pull request (not a draft) against the base branch. Then `ask-open` a `pr` ask whose body holds the PR's URL and asks Bernardo to merge it on GitHub, then say so in your conversation (the Board has no Send for a PR); then the notebook line `ASK: pr <ask id> -` with the id it printed. Never `pr-open`: that op names the effort's own PR.
4. **Wait for the merge.** The open `pr` ask stops every dispatch. The contract ticket stays `accepted`, so the drill prints its `ACCEPTED-UNMERGED` row asking for a merge: answer that row only by checking the PR with `gh pr view <url> --json state,mergeCommit`, never by merging it (Bernardo alone merges it, on GitHub). Unmerged, the row waits for the next drill with one Decisions line, as `build` §8's repeat rule says, and §8 lets you end the turn on it. Check again on his message in your conversation or his answer (from `agent-flow ask pending`), on every `RING`, and on any other turn while the ask is open; arm no timer.
5. **Merged**: its INDEX row `merged`, then `state <ticket> merged` with the PR's merge commit (`mergeCommit` from that check); `detach` the lane and archive its thread; `detach` and archive its Reviewer, if it has one; remove its worktree. Then close the ask as `init`'s Asks say (the `## Decisions` line, `ask-closed`, then drop the `ASK:` line), cut the integration branch off the new base head, and go on with the stage map.

The hand-back to `init` carries `contract PR: <url>` for the effort's own PR body.
