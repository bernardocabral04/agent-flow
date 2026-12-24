---
status: accepted
ticket: decision:03 (mod-delivery)
date: 2026-10-08
amends: 0003 (delivery), 0006 (liveness, crash in the middle of a Send)
---

# The Mod polls the Board over a unix socket, and delivery is at least once

ADR 0008 made the Mod the Board's only reach into Claude Code. This ADR settles how the two talk. A mod gets no server of its own, so the Mod has to be the side that asks. The Mod does not go through the Board's request gate (ADR 0005). The Mod loads in every session of every profile. After a `/clear`, the same process speaks under a new session id, and its rooms survive (research 01). Claupit 0.4's mod link is the model that was copied (`agentd/src/mod-link.ts`, `mod-socket.ts`).

## The decision

- **Shape.** The Mod always asks. It says *hello*, then sends a *poll* that the Board holds for up to 20 s. The poll returns at once when there is work and empty when the hold runs out. The Mod pushes its reports as *events*. The timings are Claupit's: a 45 s linked window (ADR 0008), and while the Board is unreachable the Mod retries quietly, every 5 s and then every 30 s.
- **Transport.** The Board's one process gets a third listener: a unix socket, `mod.sock`, in its state dir (`~/.local/state/matt-board/`, mode 0700). It serves only `POST /mod/*`. Its file permissions are its gate. ADR 0005's request gate is not touched. The Mod finds the socket at the fixed path `$HOME/.local/state/matt-board/mod.sock`, and test sessions override it with `MATT_BOARD_STATE_DIR`.
- **The command's reads** _(amended 2026-10-12)_. Besides the Mod's routes, `mod.sock` answers two reads from the `matt-board` command: `heard` (ADR 0010's warning) and `facts`, the hub's link facts, so `matt-board show` compiles the same live model the Board serves (main's liveness, each room's live state). Both are reads; agents still never use the Board's HTTP (ADR 0005). With no answer within a second, `show` compiles without link facts and says main is "unknown".
- **Every session links, and the Mod knows nothing about efforts.** The hello carries `profileDir` (`CLAUDE_CONFIG_DIR`, or `$HOME/.claude` when that is unset), the **Lineage**, and, per ADR 0010, the link protocol number and the CLI version. The Lineage is every session id this process has spoken for since its Mod loaded. It is kept in `$.state` so that it survives a hot reload. The Board matches links to efforts on every read. A link that matches no effort is held and never used.
- **Main.** An effort's main is the matching link whose Lineage holds the effort's latest main session id. If two links hold it, main is the one heard from most recently. A `/clear` in main therefore keeps the effort linked. The resume command in ADR 0008 names the newest id in that Lineage.
- **Rooms are reached where they live.** A room is live, and is delivered to, through whichever link's agent list names it, even if that is not the link chosen as main. The check that a Send goes only to the name main attached to the room's ticket stays.
- **Agent list.** The Mod sends its full `$.agent.list()` in the hello and again whenever the list changes. It checks after agent events (`TeammateIdle`, `SubagentStart`, `agent.spawn`, `turn.complete`), with a 2 s timer as a backstop. Because each report is the full list and not a diff, a lost event cannot leave the Board with a wrong picture.

  _Amended 2026-11-10 by ADR 0016: the Mod also sends main's turn state, the armed session crons and each tick's fire, and the link protocol number goes up._
  _Amended 2026-11-11 by ADR 0020: a poll may also return a ring for main, which the Mod submits to its own session. A ring is not a Send: it has no log, no `delivered` line and no replay, and a lost one is covered by the next ring or the watch tick._
- **Delivery is at least once.** Every logged Send of a listed room with no `delivered` line is handed to that room's link in Send-number order, one `$.session.send` each. This happens at once, on every new link, and on every list change that brings the room back. If no result arrives within 30 s, the Send is handed out again. If the result is `isDelivered:false`, the Send stays queued, the Board logs one stderr line, and the Send is retried on the next list change that shows the room. The Send log is the only queue. Startup's `redeliver` is deleted, because a fresh link after a restart does the same job.
- **Delivered and handled.** `delivered N` is appended when the Mod reports `isDelivered:true`, meaning the Send is queued at the room. No `taken` line is added. The room's Record still decides handled.
- **Last heard is kept in memory only.** After a Board restart, until main is heard again, the Main-down banner names the effort's latest journal write.

## Considered options

- **Loopback HTTP on 4470 with a gate exemption for `/mod/*`.** Rejected. No route skips the request gate.
- **A short poll every 1–2 s.** Rejected. It adds latency to every Send, and an idle session would make thirty requests a minute instead of three.
- **Claupit's socket-beside-the-mod-folder lookup.** Rejected. The Board's state dir is fixed (ADR 0006), so the lookup buys nothing.
- **Telling sessions that match no effort to back off.** Rejected. A newly charted main could show as Main down for up to a minute.
- **The current session id only, with main writing `main-session` after a `/clear`.** Rejected. A live main would read as down.
- **Only the main link counts for rooms.** Rejected. A room alive in an older process would sit offline with its Sends queued.
- **At-most-once handout, as Claupit does for its mutating commands.** Rejected. A repeated Send cannot act twice, because the room skips anything at or below its handled mark and applies only what `room pending` prints (ADR 0009). Under at-most-once, a lost handoff would leave the room hanging until it was re-spawned.
- **`delivered` when the poll answer is written, or an extra `taken` line.** Rejected. The first would count a Send as delivered even if the Mod died before sending it. Nothing would read the second.
- **The agent list riding on each poll.** Rejected. It could be up to 20 s stale, which would delay ADR 0008's instant Send unlock.
- **Persisting last-heard times.** Rejected. ADR 0006 says liveness is computed and never recorded.

## Consequences

- The socket is as private as the state directory it sits in.
- Tests drive the socket with a plain fake Mod client in place of Seam 1's inbox-writing fake profile.
- ADR 0006's rule for a crash in the middle of a Send now reads: delivery resumes whenever the room's link next shows it, with no startup pass.
