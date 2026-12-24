---
status: accepted
ticket: decision:02 (mod-delivery)
date: 2026-10-08
amends: 0003 (delivery), 0006 (liveness)
---

# The Mod is the Board's only reach into Claude Code

The Board used to reach rooms by writing teammate inbox files under the CLI's `mkdir` lock (ADR 0003). It proved main and rooms live from session records, `/proc` start ticks and team configs (ADR 0006). All of these are the CLI's private, drifting formats, and they needed the 08b team resolution and the 17b contract check to stay safe. Following Claupit 0.4, the Board now ships a **Mod** that runs inside each main session, and the Mod is the only way in. Research 01 showed that `$.session.send({to: name})`, called from a Mod timer, wakes an idle in-process teammate in under 0.5 s, and that `$.agent.list()` reports teammates as `running` or `idle`.

## The decision

- **Delivery.** The Mod delivers every Send with `$.session.send({to: <room name>})`. The inbox-file path is **retired entirely**: inbox writing, team resolution, `/proc` reading and their contract check are deleted, with no fallback. A main session without the Mod (started before the install, an older CLI, `claude -p`) cannot be reached. Its rooms' Sends queue in the Send log until main is resumed in a session that has the Mod, and replay already covers that.
- **Main's liveness.** Main is **linked**, and therefore live, while its Mod has polled or sent an event within Claupit's window. Nothing else is read to decide this.
- **A room's liveness.** A room is live while main is linked and the Mod lists a teammate with the room's name whose status is `running` or `idle`. Rooms are matched by name, because a `teammateId`'s team goes stale after a `/clear`. `agent.list()` is scoped to the live process, so the old check that a Record was stamped under main's current process goes away.
- **Other agents' liveness.** Attached Orchs and lanes, which are main's own teammates, are drawn offline on the graph when the Mod does not list them. A helper that a teammate spawns carries no liveness mark unless the Mod lists it. An offline agent never enters Requires attention, because it is main's to handle.

  _Amended 2026-11-10 by ADR 0016: a lane's step (work it left running when its turn ended) is read from the harness's files, in one module. That is the one exception to the Mod being the only way in; main's and a room's liveness are still decided by the Mod alone. The Mod also reports main's turn state, its armed crons and each tick's fire._
  _Amended 2026-11-11 by ADR 0020: the Mod also rings main: it submits the Board's one fixed line to main's own session, asking it to drill. It still writes no Record._
- **Main down** keeps its name and now means *not linked*: the Board cannot tell a stopped main from one running without the Mod. The banner reads "no word from main since <time>". The resume command names the Mod's last reported session id when that is newer than main's Status Record's, and falls back to the Status Record otherwise.
- **Send unlock.** When the Mod reports a room idle while its Record still says working, Send unlocks at once. This replaces ADR 0003's 5-minute timer. In every other case the Record still decides waiting.
- **Writes stay on the command.** Rooms' verbs and main's Status Record writes (including `main-session`) stay on `matt-board`, which writes the journal directly. That way a room can publish while the Board is down, it works without the Mod, and it can be tested from a worktree build. The Mod reports; it never writes a Record.
- **The stamped address shrinks** to `profileDir` and `mainSessionId`. `team`, `pid` and `procStart` are no longer stamped on room writes or on main's `open` and `main-session` writes. Old Records keep those fields, and the Board ignores them.

## Considered options

- **Keeping the inbox path as a fallback, or keeping it for one release.** Rejected: it keeps every private-format read and guard load-bearing, for a case that a `--resume` fixes in seconds, and two delivery paths double the tests.
- **Corroborating the Mod with session records and `/proc`.** Rejected: a Mod can only speak from inside a running process, so a recent poll is stronger proof than files that lag behind a `/clear`.
- **Moving room verbs or Status Record writes into Mod tools.** Rejected for the reasons under "Writes stay on the command".
- **Marking every unlisted agent offline.** Rejected: whether a teammate's own helpers appear in main's list is unverified, and an offline mark the Board cannot back up is a false alarm.

## Consequences

Migrating live efforts (old-shape Records, Sends queued under the old path, rooms spawned before the Mod loaded) and replacing Seam 1's inbox-writing fake profile with a fake Mod client are left to the spec.
