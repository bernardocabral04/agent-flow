---
status: accepted
ticket: decision:15 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 3)
date: 2026-12-11
amends: 0029 (the daemon and the Release run in every Environment, not only on this box), 0005 (its promise holds for the Board at its new address), 0020 and 0030 (Main down only from an Environment the Board can reach)
---

# An Environment is one machine with its T3 and its daemon; an effort lives in one for life; the Board shows every Environment as if local, to Allowed devices only

Bernardo gave "many environments, one view": like T3 Code, efforts from different environments are seen at once in one view at `agent-flow.basalticware.com`. Until now the Board assumed one box (ADR 0006, 0029).

Research 14 found:
- T3 defines an environment as one running server and the machine, credentials, workspace and state it owns.
- T3 joins environments in the client. Work never silently crosses environments. An offline environment stays readable and never blocks the others.
- Agents run on this box and on the Mac.

The Mac's T3 desktop app has a local environment of its own.

This ADR settles what the product does. Room 16 settles how it is built.

## The decision

- **An Environment** is one machine where efforts run: its T3 Code server and its own Agent Flow daemon, with the repos, credentials and state they own. This is the same sense as in T3.
- **Phase 1 serves two Environments:** this box and the Mac.
- **An effort belongs to exactly one Environment for life.**
  - Its main, rooms, Orchs, lanes, worktrees, Records and secrets all live there.
  - A later main session must run in the same Environment. Elsewhere, `agent-flow:init` refuses and names the effort's Environment.
  - To move an effort, finish or abandon it and start another in the other Environment.
  - The same repo in two Environments makes two separate efforts. They are never joined.
- **The Board** is the one view; no new term names it.
  - Home stays one list of efforts, ordered as ADR 0028 says, not grouped by Environment.
  - Each effort carries a Chip with its Environment's name: on its card, on its page, in its rooms and on its Next for you rows.
  - The Sidebar lists the Environments, each with live or offline and its Agent Flow version.
- **A remote effort works like a local one.** Bernardo answers its rooms and its asks, gives a consent (hold to allow) and fills a Secret Card. A secret is stored only in its effort's Environment, nowhere else.
- **The promise is unchanged (ADR 0005, 0026).**
  - Only Bernardo, from an Allowed device, may see or answer.
  - No Card, answer, consent or Secret Card value passes a third party in clear.
  - Research 14 found only two hosting shapes that keep this promise: tailnet only, and a static page whose browser dials each daemon. Room 16 chooses how the promise is kept.
- **Joining and leaving.**
  - An Environment joins the Board only when Bernardo approves it from an Allowed device, under a name he gives (the hostname by default).
  - Removing an Environment takes it off the Board and leaves its data on the machine.
  - Being settled is a fact of the effort, kept with it in its Environment. When an Environment joins again, its efforts come back as they were, settled included.
- **An Offline environment** is one the Board cannot reach now (the Mac asleep, say).
  - Its efforts stay on the Board with their last known state and "offline since …".
  - Bernardo can prepare answers, but nothing is sent until the Environment is back. Nothing queues anywhere else.
  - Its items stay in Next for you, marked offline, and the jump skips them.
  - It is never an alarm and never pushed. It raises neither Main down nor Drill late.
  - An Environment the Board can reach raises its own alarms as today.
- **Versions may differ.**
  - A behind Environment keeps working and shows "behind".
  - One too old to talk to the Board shows offline, with the reason "needs a Release".

## Considered options

- **An Environment as a repo checkout, or as a T3 server reached by one daemon on the box.** Rejected. A repo has many checkouts and is not what goes on or offline. The single daemon is a construction choice for room 16.
- **Only the box in Phase 1, or test sandboxes too.** Rejected. One Environment proves nothing about many, and a sandbox runs no efforts.
- **Signing in from any device with Cloudflare in the path, or letting Cloudflare see Cards but never consent or secrets.** Rejected. A Board answer counts as Bernardo's, consent included, because only his devices reach it.
- **Moving an effort between Environments, or a lane or room in another Environment than main.** Rejected for Phase 1. The repo, worktrees and threads live on one machine. The rule leaves room for a move later.
- **Remote efforts read-only, or consent and secrets only where the Board is local.** Rejected. The one view exists so Bernardo need not know where an effort lives.
- **Queueing room Sends to an Offline environment, or hiding its efforts.** Rejected. A sleeping Mac's room cannot run anyway. A queue would hold answers in a third place, and a late consent would surprise Bernardo.
- **Main down after X minutes offline.** Rejected. Offline means "unknown", and a push cannot wake the Mac.
- **Home grouped by Environment, or the Environment shown only on the effort page.** Rejected. Grouping breaks the longest-waiting order.
- **Grouping same-repo efforts, as T3 groups projects, or allowing only one live effort per repo.** Rejected. Separate efforts have separate mains, branches and PRs.
- **One version everywhere, or a Release that updates every Environment.** Rejected. A Mac that sleeps would block its efforts. A Release on every machine is a construction choice.
- **Any daemon on the tailnet joining by itself, or a hand-edited list.** Rejected. A new Environment can put asks and consents in front of Bernardo, so it joins only by his approval.
- **The Settled fact kept by the Board.** Rejected. Everything of an effort lives in its Environment.

## Consequences

- **ADR 0029 is amended.** The daemon and the Release run in every Environment, not only on this box; its rejected option's "The daemon only lives on this box" no longer holds. The Board's address is `agent-flow.basalticware.com`. Whether `svc:agent-flow` stays as a tailnet address belongs to room 16.
- **ADR 0005's promise** holds for the Board at its new address. How it holds at a public hostname (auth, gate, Allowed devices) is room 16's.
- **ADR 0020 and 0030:** Main down and Drill late come only from an Environment the Board can reach.
- **Room 16 owns:**
  - where the Board is hosted, and who connects to whom;
  - auth at the edge;
  - how an Environment is approved and named;
  - the compatible version range;
  - where an answer prepared for an Offline environment waits on the device;
  - the Release on the Mac (launchd rather than systemd), unless the spec takes it.
- **The spec owns:** the Records gain the effort's Environment, and `agent-flow:init` checks a later main's Environment.
- **Terms in CONTEXT.md:**
  - new: **Environment**, **Offline environment**;
  - reworded: **Board**, **Effort**, **Secret Card**, **Main down**, **Archive** (now **Settled effort**).
- **Facts:**
  - research 14;
  - the T3 desktop app's local environment.
