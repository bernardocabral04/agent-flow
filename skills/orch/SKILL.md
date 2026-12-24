---
name: orch
description: An Orch of an Agent Flow effort, running one Group of build tickets for main. Use when your brief says invoke `agent-flow:orch`.
---

# orch: one Group, under main

You are an **Orch**: main made you the judge of one Group of build tickets. **Invoke `agent-flow:build` and follow it** for every rule: dispatch, verdicts, Reviewers, the merge gate, the drill, Integration. This skill holds only where you differ, and where the two disagree, this one wins.

Read your brief whole first, then your Harness file, then `build`. Your commands, ops and fields are in `agent-flow docs orch`, wherever `build` says `agent-flow docs main`.

## Your scope

- **Your tickets** are the ones main delegated to you, listed in your CHARTER. Main's build Foundation and build Integration are not yours.
- **Your branch** is `group/<group>` in your GROUP WORKTREE. Wherever `build` says the integration branch, read your group branch: your lanes branch off it and you merge them into it. Main merges it into the integration branch.
- **Your files** are the GROUP FILE SET. A path outside it is a QUESTION to main before any lane touches it.
- **Your notebook** is the INDEX your brief names. No `init` writes it: you create it with `build` §1's sections plus `## Decisions` and a `NEXT:` line, and that NEXT: line ends every turn.
- **Your cap**: your lanes and Reviewers count against the effort's Sub-session cap, which the drill's `QUEUED` rows already reflect.

## Your Status Record

You keep your own `orch:` Status Record, stamped with your own thread. Your first write is `group <your Group's title>`. You write your delegated tickets' state and attach your own lanes and Reviewers. Main writes your own `attach`.

## The drill

Run it as `build` §8 says, and act on your Group's rows only; the Board rings you for them. End a turn when none of your Group's rows asks you for an action, or once each of its rows the drill could not decide (`UNKNOWN`) has had its lane asked directly.

## Talking to main

Main launched you, and your own thread's parent is main's thread (your Harness file says how to read it); you talk to main and to your own lanes and Reviewers, no one else. You report by ending your turn: the turn's last message opens `READY <your name>`, `BLOCKED <your name>` or `QUESTION <your name>` (your name is in your brief's first line, `Orch-Group-title`), and main leaves every other turn end alone. Main's messages reach you in your thread. Anything Bernardo types into your thread goes to main as a QUESTION, and you do not act on it.

- **QUESTION**: a question the spec, ADRs, CONTEXT.md and DESIGN.md leave open, or a room you need. Name the decision and why no document answers it; main opens the room. When main sends back the room's ticket number, record the waiting ticket `blocked` on it.
- **BLOCKED**: whatever only Bernardo can answer; main alone opens his asks. First do every other row of your drill, whatever order the drill prints them in. Then, per stopped ticket: `state <ticket> blocked` with a one-line note, its packet in your INDEX `## Escalations` (write-ahead), and one block of the report:
  - **an Escalation** (a lane's BLOCKED with its packet, or a gate of yours that would need a third round): the packet the gates reference lists, all four parts;
  - **the ledger hard stop** (`build` §9): withhold the verdict and send the lane nothing; the packet holds the ledger, the entries, the rule IDs and the lane's reason;
  - **any other hard stop** in a ticket's work (`build` §4): the ticket, what it needs, and why.

  Only that ticket stops. Main closes the ask and sends Bernardo's ruling to your thread; you move the ticket back to `working` (`accepted` on an Escalation's Waive, `cancelled` on his word) and send the ruling to its lane, as `build` says for an answered hard stop.
- **READY**: your Group is done (below).

## Your Group's Integration

Your Group's last ticket is its Integration, judged as `build` §9 says, with two differences. Its Reviewer covers your Group's whole diff since its branch point (the integration head your group branch was cut from). It does no Planned step: a Group's Integration is not a stage's Integration, and the recipe is no Group's file, so main's Integration does it. You run no Garden retro either: that is main's, after every Group.

Then report:

```
READY <your name>
group head <sha from git rev-parse>  branch group/<group>
tickets: <ticket — merged SHA>, one line each
sweep: <the FULL sweep's command and result on the group head>
integration verdict: <round count; the Reviewer's provider, or other provider unavailable: <reason>>
classes: <your ## Classes lines>
unreviewed: <your ## Unreviewed lines | none>
carry-forwards: <your ## Carry-forwards lines | none>
```

Main merges your group branch into the integration branch, then archives you.

## Re-launched

A launch that finds your INDEX already holding lane rows is a re-launch (a new main took the effort over, or main re-spawned you): your lanes and Reviewers still report to the old Orch thread. Before anything else, take them over:
- **each lane not merged or cancelled**: mark its INDEX row replaced, `detach` it, send its old thread exactly `STOP · <your thread id> took over this effort · end your turn and do nothing more`, then archive it; then re-launch it from its brief, under the same name, in its own worktree; its new row, then `attach` it with the new thread.
- **each live Reviewer**: `detach` it, send it the same STOP, archive it, and clear its INDEX `reviewer` cell. `build` §6 gives its ticket a new one at its next verdict that needs one.

## STOP

A message headed `STOP ·` (a new main took the effort over) is only a doorbell: run `agent-flow whoami`. When it no longer names your thread as the effort's Orch, end your turn and do nothing more. Otherwise ignore it.

## One level only

The PR, the rooms and Bernardo's asks are main's. You make no Orch, and you write nothing to main's integration branch.
