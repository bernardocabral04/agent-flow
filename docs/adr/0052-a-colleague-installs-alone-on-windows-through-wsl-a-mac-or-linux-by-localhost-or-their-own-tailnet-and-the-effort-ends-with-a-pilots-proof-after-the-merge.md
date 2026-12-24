---
status: accepted
ticket: decision:05 (effort agent-flow-2026-12-24, Room 05)
date: 2026-12-24
---

# A colleague installs alone on Windows through WSL, a Mac or Linux, by localhost or their own tailnet, and the effort ends with a pilot's proof on Windows after the merge

Agent Flow was installed by one person, on two machines of one tailnet. It now has to be installed by any colleague, on their own computer, with nobody's help. No Windows machine is at hand to test on, so what counts as proof is decided here too.

## Who and where

- **Systems.** Windows through WSL, macOS and Linux, all three in the one PR.
- **What a colleague already has.** T3 Code and one plan, Claude or ChatGPT; one alone is enough. On Windows, T3 Code means its Windows app: getting T3 to run inside the distro is the install's work.
- **Two ways in, both supported by the install.** With no Tailscale, the Board opens only on the colleague's own computer, over localhost. With a tailnet of their own, it also opens on their other devices. A company VPN stays out of this version.
- **Managed laptops.** WSL, a scheduled task and an edit to `.wslconfig` may need the company's permission. It is asked for now, and the build goes on meanwhile. A refusal stops the Windows part and goes back to Bernardo.

## What proves it

"Alone" means the guide and the install's own messages, and no other help. A step where help was needed has not passed: what was missing is fixed and the step is repeated. The company's permission, or its administrator doing the administrator's step, is not help.

| When | Where | What passes |
|---|---|---|
| Before the merge | A clean Linux machine | An agent follows the guide to the letter, from install to PR |
| Before the merge | The same machine, in a separate test tailnet | A second device of that tailnet opens the Board |
| Before the merge | A fresh user account on a Mac | An agent follows the guide to the letter, from install to PR |
| Before the merge | GitHub's free Windows runner | A rehearsal of the install and of the idle distro; never counted as proof. If WSL cannot run there, Bernardo is told and the merge is not held |
| After the merge, before the effort is done | A pilot's own Windows laptop, over localhost | The pilot, alone: installs and opens the Board; restarts, and the daemon comes back; leaves the laptop asleep for a night, and everything answers; takes a small idea to a PR; updates to a newer version |

Until the pilot passes, the guide says Windows is not proven. What the pilot finds is fixed in new PRs of the same effort.

## Considered options

- **Localhost only for every colleague**: one way in to build, explain and prove. Rejected so that a colleague with a tailnet can use their other devices; the cost is a second way in and its own test tailnet.
- **A rented Windows machine**, alone or before the pilot: rejected. It is paid, and it cannot show sleep, a closed lid or a company's policy. The free runner takes part of its place, as a rehearsal.
- **Merging only after the pilot's proof**: rejected. The PR would wait on the pilot and on the company. The cost is a `main` whose Windows install is not yet proven, which the guide states.
