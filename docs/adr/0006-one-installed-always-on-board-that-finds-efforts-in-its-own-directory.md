---
status: accepted
ticket: 12
date: 2026-09-30
---

# One installed, always-on Board that finds efforts only in its own directory

The Board's code lives in its own repo, `~/Projects/personal/matt-board`, with a private GitHub remote so builds can open PRs. It is laid out as Bun workspaces the way claupit is: `schema`, `command`, `server` and `web`. Bun is the tooling: it installs, runs the scripts, drives the Vite build and runs the tests with Bun test. The server and the command run as a built bundle on the system `/usr/bin/node`. An install script puts each build in its own versioned directory. One always-on systemd user unit and one `matt-board` shim on PATH both point at the current build. The Board finds efforts only by listing its own directory. It computes liveness from the harness every time and never records it. When an effort's main session dies, the Board keeps the effort readable and queues Sends, and it never tries to revive anything.

## The rules

- **Install and upgrade.**
  - The install script copies the build output to `~/.local/opt/matt-board/<version>/` and flips `~/.local/opt/matt-board/current`.
  - `matt-board.service` runs with `Restart=always` whether or not any effort is live; linger is already on. It and `~/.local/bin/matt-board` both point at `current`.
  - Upgrading is install, then `systemctl --user restart matt-board`. Rolling back is re-pointing `current`. Open pages reconnect on their own (ADR 0002).
  - The shim is the command matt-flow checks for at charting (ADR 0003), and it is the same for every clausona profile.
- **Process and ports.**
  - One process runs two loopback listeners. The Board is on `127.0.0.1:4470`, behind `tailscale serve --bg --https=8446`. The read-only prototype origin is on `127.0.0.1:4471`, behind `--https=8447` (ADR 0005).
  - The install script creates both serve mappings idempotently, and tailscaled persists them. No unit ever runs `tailscale serve`.
  - On start, the Board refuses to run if either serve port has Funnel on (ADR 0005).
- **Where the Board keeps things.**
  - All data goes in `~/.local/state/matt-board/`, created by the install script with mode 0700. That covers `efforts/<effort-id>/` (ADR 0004) and the Board's display state: Settled, Abandon and staged items.
  - Configuration goes in `~/.config/matt-board/`, including the Allowed-device list (ADR 0005).
  - There is no backup in v1. Losing the state directory loses the replay of every finished effort. Adding a backup later means backing up one directory.
- **Finding efforts.** The Board lists `~/.local/state/matt-board/efforts/` and nothing else. The command writes each effort's folder at charting (ADR 0004). The folder gives the repo root, the effort's `.scratch` dir, the profile's config dir, and the main sessions in order, taken from main's Status Record. The Board never scans profiles, `sessions/` or repos, and it never launches or re-spawns a session. An effort appears when it registers.
- **Liveness**, computed each time and never recorded (ADR 0004):
  - **Main live**: the effort's latest main session id is in its profile's `sessions/*.json`, that pid is alive, and its `procStart` matches.
  - **Main down**: any other case.
  - **Room live**: main is live, and the room's name is in `teams/session-<first8>/config.json` members for that main session.
  - **Offline room**: any other case. Sidecar metas survive dead rooms, so they prove nothing.

  _Amended 2026-11-10 by ADR 0016: the Board also computes each lane's verdict live, from the Mod and, for a lane's step only, from the harness's files. It records none of it; main's drill records are the only recorded trace._
  _Amended 2026-11-11 by ADR 0020: the Board's watchdog raises an alarm on Main down after 3 min and on Drill late, and rings a linked, idle main before it raises Drill late. A ring revives nothing: it reaches only a main that is already running. What the Board keeps about alarms, pushes and rings sits beside its display state and is never a Record._
  _Amended by ticket 08b (2026-10-01, research 06): on CLI 2.1.286 the session team is named once at startup, from the process's startup id, and never renamed, so after a --resume, --session-id, /clear or in-session /resume it is not `session-<first8>` of main's session id. The Board resolves a room's team as the startup team of main's process together with the stamped main process (pid and procStart)._
- **On Main down.**
  - A banner reads "main session down since <time>", with a copy button for that profile's exact resume command.
  - Every room shows as offline. Its Cards stay readable, and staging and Send still work. Sends are logged as queued and applied when the room re-spawns (ADR 0003).
  - How Main down and Offline rooms count as Requires attention is ADR 0004's rule.
- **Abandoned efforts.** A Main-down effort can be Abandoned from the Board. Like Settle, this is only display state. It moves the effort onto the Settled shelf marked abandoned, and its queued Sends stay in the log. If a main session registers for that effort again, it comes back automatically. This amends ADR 0001's rule that Settle is offered only when nothing requires attention, for this one case.
- **Harness drift.** The Board records the CLI versions it has been verified on. When an effort's main session runs a newer one, the Board shows a "harness unverified" banner and keeps working. A contract-check script re-verifies the inbox format and lock, `sessions/*.json`, the team config and the sender marking on a new version.
- **A crash in the middle of a Send.** After each inbox write, the Board appends a `delivered N` line to the Send log. On start, it delivers any logged Send that is above the room's handled mark, has no delivered line, and belongs to a live, waiting room.
- **Dev and test instances.** The state directory and both ports come from the environment. The defaults are the live values. Dev and test instances always use a temp state dir and other ports, with no serve mapping. With no registered efforts, they can never write a real inbox. Lanes test the command from their worktree build, never through the installed shim.
- **Links, not notifications.** The Board lives at one tailnet address, on port 8446, and every effort and room has a stable link. The link shape belongs to the spec and ticket 13. The Board sends no notifications in v1. The command prints a room's Board link when the room registers, and main's existing "room is open" ntfy push carries it.
  _Amended 2026-11-11 by ADR 0020: "the Board sends no notifications" no longer holds for an alarm. The Board pushes each alarm itself over Pushover: a normal push at once, and one emergency push if no Allowed device has opened the effort 30 min later._
  _Amended 2026-10-12: the Board now lives at a Tailscale Service of its own; the old address redirects there._

## Considered options

- **A package in the claupit monorepo, or code under a profile dir.** Rejected. The Board is standalone, and a profile dir would tie it to one clausona profile.
- **Bun as the runtime.** Rejected: the system Node is what the reused grill-with-ui code was verified on. **Node type stripping with no server build** was also rejected, because a bundle leaves no runtime `node_modules` to break. **Node pinned through fnm**, as claupit-agentd does, was rejected because it breaks when fnm drops the version.
- **matt-flow starting and stopping the Board per effort, or socket activation.** Rejected. The phone URL and deep links need the Board up at any time, and one owner of its lifecycle beats one per effort.
- **Running straight from the repo checkout.** Rejected. A half-built checkout, or a lane's merge, would break the live Board and every room's command in the middle of an effort.
- **A second process for the prototype origin, or unix-socket serve targets.** Rejected: one process with two listeners is simpler, and the gate is shared.
- **A nightly copy of the state directory.** Deferred.
- **Scanning every profile's sessions and team configs and guessing the repo from `cwd`, or a hand-kept list of repos.** Rejected. This effort's main session had `cwd=$HOME`, research 04 found five layouts, there are six profiles, and a list goes stale.
- **Hiding a Main-down effort, or disabling Send on it.** Rejected. Hiding loses the effort from view, and disabling Send contradicts ADR 0003's queueing.
- **Abandon as a terminal command, or no abandon at all.** Rejected. The command would add friction for a display-only change. With no abandon, a dead effort with waiting rooms would sit on home forever.
- **Blocking Sends on an unverified CLI, or no guard.** Rejected. The CLI updates often, so a block would stall efforts over harmless bumps, and no guard fails silently.
- **Ignoring a crash between logging and delivering a Send.** Rejected. The room would wait forever while the Board showed the Send as sent.
- **Dev instances sharing the live state directory, read-only.** Rejected. A dev build could still write display state, or show errors from mis-parsing live files.
- **The Board pushing ntfy when a room waits unseen.** Deferred as a follow-up in case waiting rooms go unnoticed.

## Consequences

- The system Node is updated with the system, and a restart picks up the new version. The contract check and the test suite are the guard for that too.
- The install script is the one place that touches tailscaled, the unit, the shim, `~/.config/matt-board/` and `~/.local/state/matt-board/`. Every step in it is idempotent.
- The map's open items close as follows:
  - **How an effort starts:** the Board attaches when the effort registers, and never launches anything.
  - **Where the Board serves a prototype:** the 8447 origin.
  - **Notification deep links:** stable links carried in main's existing push.
- Ticket 13 lays out the Main-down banner, Offline rooms, the queued state, Abandon and the harness-unverified banner.
- matt-flow's room-open notice includes the link the command prints. matt-flow records each change of main session, per ADR 0004, so liveness always follows the latest one.
