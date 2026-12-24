---
status: accepted
ticket: decision:18 (effort agent-flow-2026-12-24, Room 18); accepted on 2026-12-24 (Sends 1 and 2)
date: 2026-12-24
amends: 0052 and 0056 (a second page origin, for tests only), 0054 (time with the daemon not running; the yes for T3's port and for `tailscale serve`), 0058 (whose turns hold an Update, and for how long), 0059 (the Orchs are rung too), 0060 (what a yes covers; REL-12's text), 0062 (when a daemon behind the page shows at the top of home; the explanation on a repeated prompt)
---

# An Update waits only for the efforts' agents, the Board asks only for what will not happen by itself, and the proofs before the merge use a temporary test page

Reading ADRs 0051 to 0062 against the code left nine cases in which none of them says what the user sees or waits for. They are settled together here.

## The decision

**Updates**
- An Update waits while an agent of an open effort is mid-turn, or an agent one of them launched. Other conversations in the same T3 do not hold it: an Update restarts the daemon, not T3, and only the efforts use what it changes. When T3 does not answer, nobody can tell, so it waits.
- The wait has no limit. The Environment's panel says since when and for whom. After 7 days it goes to the top of home, with `agent-flow update`, which installs at once.
- A daemon one protocol behind the page shows at the top of home only when it will not catch up by itself: automatic Updates are off, a yes or a Prerequisite is missing, the Update failed, or 7 days have passed, whatever the reason. Until then only the panel says it. A daemon too old for the page is always at the top.
- None of this is pushed.

**A browser that asks again for localhost.** Firefox does, in every new tab and after a restart, unless "Remember" was ticked. The page shows a short explanation, the reminder to tick the box, and Continue; only that press makes the call. It covers only what belongs to that Environment.

**Alarms** count only time in which the daemon was running. The computer asleep or off, the user signed out and WSL stopped all count for nothing. The times the Board shows, such as how long there has been no sign, stay real.

**The drill turned on in mid-build** rings main once, and once each Orch that still has work. Turned off, neither gets a message.

**The proofs before the merge** (ADR 0052) use a second public address, temporary and marked as a test, that serves the effort's page and guide. Only a test Release's daemon accepts it. It goes when the proofs are done. This chooses the way; publishing it needs its own consent.

**Changes that need a yes**, named in the Install's one list with the others:
- On Linux with a tailnet, `sudo` only for publishing Agent Flow's own addresses with `tailscale serve`. A user who can already do so without `sudo` is not asked. It is asked again when the Way in changes or Agent Flow is uninstalled, and an Update that has to publish again waits for the yes.
- On Windows, when T3 already runs as a service with no fixed port: giving it one restarts T3 and changes its address. After the yes, the Install waits until no agent of that T3 is mid-turn, efforts' or not, because T3 itself stops. It ends by showing the new address. With no terminal, it stops before touching the port and says what is missing.

## Considered options

- **Every agent on the T3 holds an Update.** Rejected: a machine busy with other work might never update.
- **Installing after 24 hours even mid-turn.** It does little harm: a command fails for some seconds, and an agent may hold old instructions with a new command. Rejected while a long wait is the exception; reopen it if it becomes the usual case.
- **The wait shown only in the panel.** Rejected: a machine could stay weeks behind with nobody knowing.
- **Every daemon behind at the top of home**, as ADR 0062 had it. Rejected: each protocol change would ask everyone for what was about to happen by itself.
- **Making the browser's call at once, or the full explanation each time.** Rejected: the prompt looks like a security alert the second time too, and the full text is too much for someone who has read it.
- **Counting the time with the computer off.** Rejected: to the user it is the same night.
- **Main tells its Orchs that the drill is on.** Rejected: it depends on main remembering.
- **A first PR to `main` with the page alone**, so that the proofs use the real address. Rejected: it splits the PR, and the live page would speak of a Release that is not out.
- **`tailscale set --operator`**, which gives the account Tailscale for good. Rejected: every program and agent of the account could then change it. Reopen it if publishing turns out to be frequent.
- **Stopping for the user to run the `sudo` line.** Rejected: one more step to get wrong alone.
- **Restarting T3 without asking, or as soon as the yes is given.** Rejected: the first moves the address of a program the user already uses without telling them, the second cuts their agents.

## Consequences

- If only the daemon stops while the rest of the machine runs, an alarm comes that much later.
- During the proofs, whoever knows the test address can read the guide of an unreleased version.
- A user who never ticks "Remember" in Firefox presses Continue in every new tab.
- `tailscaled` lets any local user read its state on Linux, and only root or the operator change it (its source, v1.104.7), so the daemon's gate needs no `sudo`.
- REL-12's list of what a yes covers gains `tailscale serve` through `sudo` and T3's port. REL-9 and API-3 gain the test page's exception.
- **Terms in CONTEXT.md:** **Update** and **Alarm** (reworded).
