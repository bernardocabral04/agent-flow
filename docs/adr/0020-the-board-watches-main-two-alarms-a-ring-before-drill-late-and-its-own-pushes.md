---
status: accepted
ticket: decision:05 (drill)
date: 2026-11-11
amends: 0001 (what the Board writes to an agent; the asks' pushes), 0004 (what Requires attention), 0006 (the Board revives nothing; the Board sends no notifications), 0007 (the banners and the attention table), 0008 (what the Mod does), 0011 (what the Board hands the Mod)
---

# The Board watches main: two alarms, a ring before Drill late, and its own pushes

The drill (ADR 0016) lets main see a lane that has stopped. Nothing sees main. A main whose process died, whose watch tick was lost in a restart, or that sits in one turn for hours cannot report it, and its lanes stall behind it. The liveness-drill proposal gave the Board a watchdog for this: "no drill record for 2 ticks raises drill late, with ntfy". ADR 0016 then took its ground away. Main records a drill only when its result changed, so the Board cannot count missed drills. What the Board does hold, live, is more: from the Mod, whether main is linked, in a turn or idle, its tick armed and when it last fired; from its own drill, every diagnosis and how long it has held. Two facts from this box shaped the pushes: ntfy has no topic here (`~/.claude/ntfy.conf` does not exist, so `ntfy-push.sh` sends nothing), and Pushover works and has levels.

The **watchdog** is the Board's own check on main. This ADR settles what it raises, what the Board does before it tells Bernardo, what he sees, and what is pushed.

## The decision

- **Two alarms.** An **alarm** is what the watchdog raises on an effort that is stopped because main is not doing its job.

  | Alarm | Raised when | What Bernardo does |
  |---|---|---|
  | **Main down** | main has not been linked for 3 min | resumes main; its lanes and rooms went with it |
  | **Drill late** | main is linked, and either the tick rule or the ticket rule below holds | goes to main's terminal: tells it to drill if it is idle, interrupts it if it is stuck in a turn |

  - **The tick rule.** Main is idle and its watch tick is not armed, or an armed tick has not fired for 25 min (the drill's own `TICK-MISSING` limit in ADR 0019: the 15 min interval plus 10 min of slack).
  - **The ticket rule.** A ticket has asked main for an action for 45 min when the action gets someone moving (a re-spawn, a wake, a probe, a reply, a tick repair), or for 90 min when it is queued work (a review, a merge, a dispatch, stopping a lingering lane). It holds whatever main is doing. Unknown counts as asking main for an action.
- **When the watchdog is silent.** It watches an effort from charting until it is finished. It raises nothing for an abandoned effort, nothing while main is stopped on an ask to Bernardo (that already waits on him), and nothing from a fact it could not read: when the Mod does not report main's turn state or tick, the tick rule raises nothing, and the ticket rule and Main down still work.
  _Amended 2026-11-11 by ADR 0023: a `pr` or `fyi` ask and a handed-back effort keep the watchdog silent. Under an open hard stop it is silent only while nothing is left for main to serve: no ticket has a lane except those the open hard stops name, no ticket is dispatchable, and no room is open._
- **The Board rings main first.** A **ring** is one fixed line the Board has the Mod submit to main's own session. It carries no facts and no instruction: main runs the drill and acts on what the drill prints, as a room treats a Send's doorbell (ADR 0009). The Board rings an idle main:
  - when a ticket starts asking main for an action;
  - when main has been idle 2 min with no tick armed, or an armed tick is 25 min late.

  At most one ring per effort every 5 min. Never while main is in a turn, because it drills when the turn ends. Never for anything that waits on Bernardo. A ring is not a Send and not a Record, and main never replies to it.
- **Drill late after a ring.** Under the tick rule the alarm is raised when, 5 min after the ring, main has taken no turn or its tick is still not armed. When the Mod cannot ring (the call fails its probe, or main runs an older Mod), the alarm is raised at the same limits with no ring.
- **The watch tick is now the floor.** With the ring, a stall is acted on in about 2 min, not at the next tick. The tick still runs: it is what works when the Board is down or main has no Mod.
- **An alarm Requires attention.** It is one row per effort on the home table, saying in words where Bernardo acts (main's terminal). It is counted in the Sidebar and on the phone and named in the ETA's "waiting on you now". A lane's or a room's diagnosis alone never Requires attention, whatever its age: it is main's until an alarm is raised.
- **What a ticket shows.** A chip while its diagnosis asks main for an action or is Unknown: the diagnosis and how long it has held (`STALLED 25m`). A ticket that waits on Bernardo reads "needs you" as today, and a fine one shows nothing. The ticket's detail always shows the drill's whole row: the diagnosis, its reason and the action it asks of main.
- **What main shows.** One live line: its turn state and since when, when its tick fires next or that none is armed, and how many tickets wait on it with the oldest age. There is no "last drill" time.
- **The Drill late Banner** says which rule fired, since when, and what to do. Banners order: Main down, Drill late, Harness unverified, merged. Main down and Drill late never show together.
- **The Board sends the push itself**, over Pushover. One normal push when the alarm is raised. One emergency push (the level `pushover-alert.sh` sends: it rings through Do Not Disturb and repeats until acknowledged) if no Allowed device has opened that effort on the Board 30 min later. Then nothing until the alarm clears. Opening the effort is the acknowledgement; there is no button and no pause control. There are no night hours.
- **A push is never spam.**
  - One push per alarm. An alarm that clears and comes back within 30 min is the same alarm.
  - Nothing is pushed when an alarm clears.
  - Efforts that alarm within 2 min of each other (a box reboot) share one push.
  - No alarm is raised in the first 3 min after a Board start, and a push already sent is never sent again.
  - An effort already Main down on the day the watchdog ships raises nothing.
    _Amended 2026-11-11 by ADR 0023: it is taken as under a Main down alarm that stands from before. It keeps its Requires-attention row and its Banner, and neither push is ever sent for that spell. Once its main is linked it is watched like any other._
- **What a push says.** The effort, the alarm, since when, the reason in one line, and the Board link. Never the resume command, and nothing from a transcript. A push that could not be sent is said on the alarm's Banner and its row.
- **What the Board keeps.** Which alarms are raised, what it pushed and when it rang sit beside its display state (ADR 0006), so a restart neither repeats nor forgets a push. None of it is a Record, and none of it is shown under the Scrubber.

## Considered options

- **Counting missed drills** (the proposal's "no drill record for 2 ticks"). Rejected: ADR 0016 records a drill only at a change, so a quiet healthy hour has no record to count.
- **The tick rule alone.** Rejected. A main stuck in one turn for hours, or one that drills and does not act, would raise nothing.
- **The ticket rule alone, at 30 min.** Rejected. An idle main with no tick will certainly never drill, and the alarm would still wait until a ticket had lost half an hour.
- **Never ringing: the Board only shows and tells Bernardo.** Rejected. Every lost tick would wake him, and a stall would still sit for up to 17 min while the Board already knew.
- **Ringing only for a lost tick.** Rejected. It keeps the tick as the engine for lane trouble the Board sees within seconds.
- **A ring that carries what the Board found.** Rejected. The Board would then instruct main. A bare line leaves the drill, which main runs itself, as the only thing main acts on.
- **A lane's diagnosis as Requires attention.** Rejected. A stalled lane is main's for as long as main is working (ADR 0008's offline agent), and the count would stop meaning "stopped until Bernardo acts".
- **A "last drill" time on main.** Rejected. It would move only at a change and read as stale when everything is fine.
- **A chip on every ticket, `OK` included; or trouble chips only.** Rejected. The first buries the one ticket in trouble. The second hides a lane whose question main has not answered, and how long any ticket has waited on main.
- **An emergency push at once.** Rejected. A main that dies at 03:00 would ring through Do Not Disturb 3 min later.
- **A normal push only.** Rejected. An effort could sit stopped all night after one push Bernardo slept through.
- **ntfy first, Pushover after an hour** (the proposal's). Rejected. ntfy has no topic on this box, and one event would travel on two channels.
- **Main sending the push.** Rejected: main cannot report its own death.
- **An acknowledge or pause control on the Board.** Rejected. The Board already knows an Allowed device opened the effort, and Abandon covers an effort Bernardo has given up.

## Consequences

- ADR 0001's "the only thing the Board writes to an agent or an effort is a room Send" now has one more case: a ring to main. ADR 0006's "it never tries to revive anything" holds: a ring reaches only a main that is already running. ADR 0006's "the Board sends no notifications" no longer holds for an alarm. Main's own pushes (a room is open, a hard stop, the PR) stay main's.
- The ring uses `$.prompt.submit`, which is in the engine's 2.1.322 plugin types and has not been run live. The build's Mod ticket probes it against the real CLI first (ADR 0010). The link protocol number goes up with ADR 0016's.
- The Board, an always-on service, now needs Pushover's credentials. Where it reads them is the spec's.
- **ADR 0019's effort rows count like a ticket's row.** `TICK-MISSING`, `TICK-EXPIRING`, `DISPATCHABLE` and `PARKED` ask main for an action, so the ticket rule times them too, and main's live line counts them. A tick repair and `PARKED`'s `NEXT:` get someone moving (45 min); a dispatch is queued work (90 min). A room's row counts as a ticket's, since a room has one ticket. A third trouble in a row is main's hard stop (ADR 0019), with main's own Pushover: it raises no alarm, because main is then stopped on an ask.
- ADR 0019 (decision ticket 04) was accepted beside this one. The tick rule's 25 min is its interval plus its tick slack, and follows them if they change. The diagnosis names, and which ones ask main for an action, are its tables'. Its watch tick ends at the hand-back; no alarm follows, because main is then stopped on the PR ask. Its ring-like `PENDING NN` goes from main to a room; a ring goes from the Board to main.
- "The build runs without its drill" (ADR 0019) is told by main, once, as an FYI under matt-flow's existing policy: main's quiet push. This ADR adds no channel and no third alarm for it. The ticket rule covers rows that stay Unknown.
- The chip, the Banner and main's line take room 09's rows: the diagnosis chip is its own component with its words in the schema (CHIP-10, CHIP-14), the Banner is its own `<Kind>Banner` with its title in `BANNER_TITLES` (BAN-10 to BAN-12), and main's line is a composed status line (CHIP-15), never a state word on the graph's main node (ADR 0007). Where the line sits is the spec's.
- Chips are live only. Under the Scrubber the Board shows drill records, with no age, and while Main down it shows no chips (both ADR 0016).
- Every time in this ADR is a named default that the spec lists.
- ntfy's missing topic on this box concerns main's quiet pushes under matt-flow. It is not this effort's to fix.
- Nothing watches the Board itself. systemd restarts it (ADR 0006).
- The terms Watchdog, Alarm, Drill late, Ring and Push are in CONTEXT.md, and Requires attention, Mod and Banner are widened.
