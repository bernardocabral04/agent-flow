---
status: accepted
ticket: decision:07 (effort agent-flow-2026-12-24, Room 07); accepted on 2026-12-24 (Sends 1 to 3)
date: 2026-12-24
amends: 0034 (T3 as a background service on every system, not only the Mac; on Windows the gate asks the Windows Tailscale), 0031 (on Windows an Environment is the distro), 0020 and 0030 (time asleep does not count toward an alarm)
---

# One shape on every system: T3 and the daemon as services, on Windows inside WSL, kept up by a logon task

A colleague installs alone on Windows through WSL, on a Mac or on Linux (ADR 0052). An effort runs for hours, so its T3 and its daemon must live without a terminal or an app open. WSL works against that: it stops an idle distro after 15 s even with systemd services running, and nothing starts a distro when Windows starts.

None of the Windows part has been run. It is read from the docs and source of WSL 3.0.5 and T3 0.1.17.

## The decision

**On every system**, T3's server and the daemon run as services of the same machine: `t3 service install` beside `agent-flow.service` (or the LaunchAgent). The T3 desktop app is only a client of that service, as on the Mac since ADR 0034's amendment of 2026-12-14. On a Mac and on plain Linux the app's own server is turned off, because app and service share one `~/.t3` and only one can serve it; the threads stay.

**Windows adds only this:**

- **Where.** Both services run in the WSL distro the install is run in. It needs systemd and WSL 3.0.5 or later; an older WSL stops the install with the command that updates it. Ubuntu is what the guide recommends and what is proven. Another distro gets a warning, not a refusal.
- **Staying up.** `[general] instanceIdleTimeout=-1` in `%UserProfile%\.wslconfig`, and a scheduled task of the user's own, not elevated, that starts the distro at logon and again every few minutes. The repeat also brings it back after a WSL update stops it.
- **Who changes Windows.** The install shows both changes, asks for one yes, and makes them, leaving the rest of `.wslconfig` as it was. It never runs `wsl --shutdown`, which kills everything in WSL: the user does. When a company's policy refuses a change, the install stops, names it, and shows the text to send to the company.
- **Reaching the daemon.** A browser on Windows uses `127.0.0.1:4480`, and `4481` for Prototypes, through WSL's own localhost forwarding. The daemon keeps binding loopback only. The ports are fixed. The install tests them **from Windows** and stops, naming the program that holds one: a taken port leaves the daemon healthy in Linux while the browser talks to something else.
- **T3's port.** The service in the distro gets a fixed port of its own, away from 3773, so the app can also keep its Windows server and the threads there. Efforts live only on the distro's side.
- **A tailnet of the user's own.** Tailscale runs on Windows, not in the distro, as Tailscale recommends. It publishes the daemon's port, and the daemon's gate asks the Windows Tailscale who is calling. Who gets in is the gate's own decision (ticket 14).
- **Idle sleep.** T3 already keeps Windows awake while agents work, but by its source it cannot find `powershell.exe` when it runs as a service. The install puts that folder on the PATH T3 reads from `~/.profile`.

**Sleep, on every system.** Work freezes and goes on at wake; the Board shows the Environment as Offline meanwhile (ADR 0031), its words unchanged. Time asleep does not count toward an alarm, and a wake gets the 3 minutes of grace a daemon start gets. Today the watchdog counts wall time, so a night asleep could raise a false Drill late.

## Considered options

- **The Windows app's "WSL only" server.** Rejected: closing the app stops every agent, and its port can move.
- **A task that runs before anyone signs in.** It survives a sign-out and a power cut. Rejected: it needs a right that only administrators have by default, and there are reports of WSL's Linux GUI crashing in that mode, which may break T3's browser.
- **Starting WSL by hand.** Rejected: the daemon would not come back after a restart, which ADR 0052's proof asks for.
- **Printing the Windows commands, or changing Windows without asking.** Rejected: more steps to get wrong alone, or a setting that changes every distro without the user knowing.
- **Ports the user can choose.** Rejected for now: one address in every guide and message. Reopen it when someone cannot free a port.
- **Tailscale in the distro, or localhost only on Windows.** Rejected: the first goes against Tailscale's advice when Windows has it too, the second against ADR 0052.
- **The app's server accepted on a Mac and on Linux.** Rejected: two shapes to explain and to prove.
- **Ubuntu only, or a distro made for Agent Flow.** Rejected: the user's repos and accounts are already in theirs.

## Consequences

- On Windows nothing runs between a restart and the sign-in, and signing out stops everything. The guide says to lock the screen instead. Closing the lid still sleeps the laptop.
- When WSL stops, T3 continues the cut turns when it is back, as after any restart of T3.
- The same yes covers the steps in the distro that need `sudo`: linger, and, below WSL 3.1.0, turning off Ubuntu's `systemd-timesyncd`, which fights WSL's own clock. The device session refuses a proof more than 60 s off.
- WSL's PATH carries Windows folders with spaces, which the Release refuses today (`SAFE_PATH`, `scripts/release.ts`). They are left out of the daemon's PATH.
- Repos belong on the distro's disk, not under `/mnt/c`.
- The Release writes outside the Linux home for the first time, and sets up T3's service on Linux too (REL-1, REL-5; ticket 11).
- **To prove.** On GitHub's Windows runner: that a user may create the task without an administrator, that the distro stays up idle, and that the ports answer from Windows. By the pilot: the restart and the night asleep. If the task needs an administrator, its choice is put to Bernardo again. A tailnet on Windows stays unproven, and the guide says so.
- **Left to the spec:** T3's port on Windows, and the task's interval.
- **Term in CONTEXT.md:** **Environment** (on a Windows computer, the distro in WSL).
