---
status: accepted
ticket: the drill effort, `https://github.com/bernardocabral04/matt-board/blob/main/.scratch/drill/issues/07-command-verb-pattern.md` (room 07, accepted by Bernardo on 2026-11-10)
date: 2026-11-10
---

# A verb may declare a result code: its exit code carries what it found

Every `matt-board` verb exits 0 (ok), 1 (the verb refused or failed) or 2 (a usage error or a refused instance config). The liveness drill needs its exit code to say what it found, so main can branch on it at every watch tick: nothing to do, act, or a probe failed. Under the existing contract those two meanings clash on 1: `no effort …` and any uncaught throw exit 1, which a tick would read as "act on the rows".

A read-only verb may now declare a **result code**. It follows the convention of `diff` and `grep`. Every other verb keeps 0, 1 and 2 as they are.

## The rules

- **The codes of a verb with a result code:**

  | Code | Meaning | What it printed |
  |---|---|---|
  | 0 | It ran and found nothing to act on. | Its report. |
  | 1 | It found something to act on. | Its report, which holds what to act on. |
  | 2 | It could not answer in full: a usage error, a refusal or a failed source. | The one failure line on stderr, when it printed no report. |

- **Exit 1 always comes with a report.** A failure of the verb itself is never 1, so it never reads as "act" and never as OK.
- **The verb declares it.** Its entry in `VERBS` (`command/src/main.ts`) says so. `main` exits 2, not 1, when such a verb throws.
- **Only a read-only verb may declare one.** A verb that writes a Record keeps 0, 1 and 2: its caller needs to know whether the write landed, and nothing else.
- **This ADR fixes what each code means, not when the drill gives it.** Which findings count as "act", when a source counts as failed, and which code wins when one report holds both, are the drill's own decisions (ADR 0016 and drill ticket 04).

The recipe states this as rule VRB-14, with VRB-2 and VRB-5 reworded to point at it.

## Considered options

- **Keep one contract; put the result on the first stdout line.** Rejected. Exit 0 would no longer mean "nothing to do", so a caller that reads only the code takes a failed probe or a stalled lane for OK. A shell or a hook could not branch on it.
- **Keep one contract; give the results new codes** (3 act, 4 a probe failed). Rejected. Nothing collides, but the caller learns five codes, three of which mean the same thing: not OK, fix it. It also departs from the drill proposal's 0, 1 and 2 for no gain.
- **Change every verb to the new meaning.** Not considered further. A write verb has nothing to report but whether the write landed.

## Consequences

- The header comment of `command/src/main.ts` and `STUBS.md` state two contracts: the default, and the result code.
- `matt-board drill` is the first verb with a result code. Until it exists, rule VRB-14 has no exemplar.
- A skill that runs a verb with a result code needs one line per code, and treats 2 as "no answer", never as "nothing to do".
