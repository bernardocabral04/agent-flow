---
status: accepted
ticket: decision:20 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 3)
date: 2026-12-11
amends: 0020 (the daemon sends every push, not only an alarm's; Web Push beside Pushover; quiet hours hold what is not an alarm), 0026 (main no longer pushes its asks), 0029 (`agent-flow:board-block` leaves the skill set; ntfy retires)
---

# Only an Environment's daemon pushes: Normal by Web Push, Emergency by Pushover, quiet hours per device, and the board-block retires

ADR 0029 left notifications and `agent-flow:board-block` to graduate on the map. Today main and rooms push through scripts in `~/.claude`: ntfy (quiet) for a room waiting and a stage merged, Pushover (urgent) for the PR, a contract PR and a hard stop. The Board pushes only its alarms (ADR 0020). ntfy has no topic on this box, so the quiet pushes reach nobody. In agent-flow, main may be Codex, which has none of those scripts. ADR 0034 already says each daemon sends its own alarms and pushes, and makes the Board an installable page, which can take Web Push. ADR 0031 says no Card, answer, consent or Secret Card value passes a third party in clear, and Pushover's servers read what they carry.

`board-block` is a Claupit Interactive Block. Main is a T3 thread (ADR 0027), T3 has no blocks, and Claupit and T3 never mix.

## The decision

- **Only the daemon pushes.** Each Environment's daemon pushes for its own efforts. A push is born when something starts to Require attention. Main, rooms and lanes never push, and no skill holds push credentials. An Offline environment pushes nothing (ADR 0031).
- **Two levels.**
  - A **Normal push** goes by Web Push to the installed Board on each device that takes pushes. It carries the Card's title and respects the device's Focus. Web Push is encrypted end to end, so the push service sees only ciphertext.
  - An **Emergency push** goes by Pushover at emergency priority. It rings through Do Not Disturb and repeats until acknowledged. It carries nothing from a Card: the effort, the reason in one line (`hard stop for 30 min`), and the Board link.
  - ntfy retires.
- **Which events push.**

  | Event | Push |
  |---|---|
  | A room starts waiting (it opened, or a new Round after a Send) | Normal |
  | An FYI ask | Normal |
  | A hard stop, a consent ask and a Secret Card included | Normal; Emergency if no Allowed device opens the effort within 30 min |
  | The PR is ready (the hand-back) | Normal |
  | Main down, Drill late | Normal; Emergency after 30 min (ADR 0020, unchanged) |
  | A ticket or stage merged, an effort finished, an Environment offline, any lane event | nothing |

  Opening the effort on an Allowed device acknowledges an Emergency, as in ADR 0020.
- **No push for what is on screen.** No Normal push is sent while an Allowed device has that effort open and visible. The Emergency clock runs anyway.
- **Each device chooses.** When it pairs with an Environment, a device chooses whether it takes pushes: the phone does by default, other devices do not. Bernardo changes this later in the Board's settings.
- **Quiet hours belong to each device.** Each device that takes pushes has its own quiet hours.
  - During them, Normal pushes are held for that device. When they end, it gets one summary push ("N things wait for you", linking to Next for you), sent only if something still waits.
  - A hard stop does not escalate while every device that takes pushes is in its quiet hours. Its 30 minutes restart when the first device leaves them.
  - An alarm escalates at any hour.
- **`board-block` retires.** It does not enter agent-flow. The Board, installed on the phone, and `agent-flow:status` in any conversation cover what it showed.

## Considered options

- **Main pushes its own asks and rooms, and the daemon pushes only alarms (today's split).** Rejected: two senders mean two policies and no single place to dedupe or silence. A Codex main has no push scripts, and every skill would need credentials.
- **A hard stop and the PR in Emergency at once (today's urgency).** Rejected. A hard stop stops only its ticket (ADR 0023), and the PR stops nothing. If either sits unanswered, it escalates like an alarm.
- **Everything Normal, only alarms escalate.** Rejected. A hard stop could then sit all night after one push.
- **Everything by Pushover, never with a Card's text.** Rejected. A Normal push could not say what is asked.
- **Everything by Web Push, no Emergency.** Rejected: Web Push cannot ring through Do Not Disturb, so ADR 0020's escalation would be lost.
- **Pushing whatever is on screen anyway.** Rejected. Every new Round would ring the phone while Bernardo answers the room on the Mac.
- **No quiet hours (ADR 0020's stance), and a per-effort mute.** Bernardo chose quiet hours. A mute per effort would hide exactly the effort that stopped.
- **Quiet hours that also hold alarms.** Rejected. An alarm means the whole effort has stopped, which is the case ADR 0020 wakes him for.
- **Quiet hours that hold only Normal pushes.** Rejected: a hard stop can wait for the morning.
- **Dropping held pushes, or releasing them one by one.** Rejected. Dropping them leaves the morning blind until the Board is opened, and releasing them one by one is a burst.
- **One global quiet-hours setting (recommended by the room).** Bernardo chose per-device hours.
- **A hard stop's escalation held while any one device is quiet.** Rejected. An awake device should hear a hard stop that has waited 30 minutes.
- **`board-block` kept as a Claupit-only skill, or rebuilt for T3.** Rejected. No main can draw a Claupit block, so keeping it ties agent-flow to Claupit, and a T3 equivalent needs a change to T3's code, which is out of scope.

## Consequences

- **ADR 0020 is amended.** The daemon now pushes for rooms, asks and the PR too. Normal pushes go by Web Push, and Pushover carries only Emergency pushes. Its "no night hours" holds for alarms only; per-device quiet hours hold Normal pushes and a hard stop's escalation. Its rules that keep pushes from becoming spam (one push per alarm, a shared push for a reboot, none on clearing) stand.
- **ADR 0026 is amended.** An ask is still pushed to Bernardo's phone, but by the daemon, never by main.
- **ADR 0029 is amended.** The skills are `agent-flow:init|room|lane|build|status`, with no `board-block`. Notifications have no skill of their own.
- matt-flow's `## Notifications` section and the push steps in its skills (an ntfy event on OPEN, Pushover with the PR URL) have no counterpart in agent-flow's skills (ticket 17).
- Each Environment needs Pushover's credentials and a Web Push key pair. Each device's push subscription, push choice and quiet hours are kept by every Environment it pairs with. How they get there is the spec's.
- An Emergency push reaches the devices on the Pushover account, which is not the list of Allowed devices.
- T3's own notifications (the Mac app's) are T3's settings, not agent-flow's.
- Every time in this ADR (30 min) is a named default that the spec lists.
- Terms in CONTEXT.md: **Push** (reworded), **Normal push**, **Emergency push** and **Quiet hours** (new).
