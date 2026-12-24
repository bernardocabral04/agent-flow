---
status: accepted
ticket: decision:11 (effort agent-flow-2026-12-15, Room 11); accepted by Bernardo on 2026-12-15 (Send 3)
date: 2026-12-15
amends: 0042 (a folded Environment's icon and dot), 0044 (the two-line effort row, the device icon on every row, the Count's size, a Legacy row), DESIGN.md (a live state tone, the Accessibility floor's exceptions, the Count, the State badge)
---

# The Sidebar's leftovers: a live green, a dot per Environment state, T3 Code's machine icons, one-line effort rows with a State badge on the Project mark

Writing the spec for this effort turned up six look questions that ADRs 0042 and 0044 leave open or answer two ways (spec, "Contradictions between sources" 4 to 7, and the Settled Legacy row and ADR 0046's blue dot):
- ADR 0042 asks for a green live dot, but DESIGN.md has no green.
- A folded Environment's wordless dot is not among ADR 0048's exceptions.
- ADR 0042 draws `server` for every Environment, while ADR 0044 draws `laptop` for a Mac.
- ADR 0044's Count (16 px, 11 px text) breaks DESIGN.md's 12 px floor.
- A Legacy effort has no Environment for ADR 0044's line 2.
- ADR 0046 does not say whether an outstanding Send's blue dot pulses.

While these were settled, Bernardo replaced ADR 0044's line 2 altogether: an effort's state now sits on its Project mark. The prototype is `.scratch/project-identity/ROOM-11-PROTOTYPE.html` v3, captured on branch `proto/project-identity-room-11`. The accepted look is every section's recommended option, including section 3. Its data is fake, and its layout code is not to be reused.

## The decision

### Effort rows

- **One line.** An effort's Sidebar row is its 16 px Project mark, its title across the row (truncating at the end), and, while anything waits on Bernardo, the amber Count at the right. ADR 0044's line 2 (the Environment and the state word) is gone.
- **The State badge.** The effort's state sits on the mark's bottom-right corner, cut out of the mark by a 1.5 px ring in the row's colour:
  - **working:** a 6 px blue dot, pulsing on `--loop-pulse` like every working dot, still under reduced motion;
  - **merged:** a 9 px teal check (the done tone, as merged reads everywhere);
  - **broken:** a 6 px coral dot;
  - **its Environment offline:** a 6 px hollow ring.
  - A waiting effort has no badge, because the Count says it. Every other state (ready, between tickets) has none either.
- **Its words.** The badge has no word. The state is in the row's accessible name and tooltip (`Work / Basalticware / Bakery · on the box · working`).
- **The Environment** leaves the row. It is named only in that tooltip and on the effort's page. Two Projects of one name on two Environments are told apart there.
- **The Count** is a 16 px pill with 12 px text (`--count-h-row`), so DESIGN.md's 12 px floor holds with no exception.
- **A Settled Legacy effort** is a one-line row with the neutral folder (no badge) and the `matt-board` chip at the title's right. `abandoned` is in its tooltip and on its page.

### Environments

- **The live tone.** A new state tone, **live (green)**: `--live-text` and `--live-fill`. Dark is `#4ade80` for both. Light is `#137333` for text (5.1:1 on the rail) and `#15803d` for fill (4.3:1 on the rail). It is a hue of its own, apart from the done teal and the brand lime.
- **A dot per state**, folded:
  - live and behind: green (it works; behind shows when open and in the tooltip);
  - connecting: a dashed outline;
  - offline: a hollow ring;
  - needs a Release, pair again and not an Allowed device: coral;
  - this device's clock is off: amber, as its chip.
- **The folded dot's words.** The dot has no word. The state's words are its accessible name and its tooltip (`live: it answers this device`).
- **The icon is the Environment's Machine kind, as T3 Code has it.** Each T3 Code server detects its machine and lets Bernardo set another in its Settings, Icon (T3 0.1.16: `settings.environmentIcon`, else `platform.machine`, else `server`; `resolveEnvironmentMachineKind`).
  - The daemon reads that value from the T3 on its machine and follows it live, as it follows Projects (ADR 0043). The open Environment says it comes from T3 Code.
  - The Board draws T3 Code's seven icons: Lucide `server`, `cloud`, `monitor` (Desktop) and `laptop`, plus T3's own Linux penguin, Mac mini and Mac Studio.
  - The same icon shows wherever the Environment is drawn.

### Rooms

- **An outstanding Send's blue dot is still.** It pulses only once the room marks itself working, so a still blue dot means "the room has your Send", and a pulsing one means "the room is working".

## Considered options

- **The live dot in teal, or in today's neutral.** Rejected for a green of its own. Teal is done, and the neutral dot is not the green Bernardo asked for.
- **Behind in amber**, or **two tones only** (green, or hollow for everything else). Rejected. Amber in the Sidebar means something waits on Bernardo, and a Release is housekeeping. Two tones hide what needs him.
- **A word on the folded Environment always, or only where Bernardo must act.** Rejected for the dot alone, as Bernardo said in ADR 0042 ("sem 'live'").
- **One icon per OS from the daemon's build target, the Environments section always `server`, or `server` everywhere.** Superseded by Bernardo's answer: the icon is set per Environment, as in T3 Code.
- **An Icon menu on the Board, stored by Agent Flow.** Rejected. It would be a second place to set the icon, and it could disagree with T3.
- **Lucide stand-ins for T3's three own drawings** (`square-terminal`, `square-dot`, `pc-case`). Rejected: they do not look like T3's.
- **The 16 px Count with 11 px text** (an exception to the floor), or **the 20 px Count**. Rejected for 12 px text in the 16 px pill.
- **ADR 0044's two-line row**, with the Environment and the state word on line 2. Replaced by Bernardo's one-line row with the state on the mark, which the folded strip already does.
- **A green check for merged.** Rejected. Green is the live tone, and merged is teal everywhere else.
- **Badges for every state, or only working, merged and broken.** Rejected for those three plus an offline Environment's ring: without line 2, the ring is the row's only sign that nothing reaches that effort.
- **An 8 px badge** (the Dot's size). Rejected: at 16 px it covers the Project's logo.
- **The Environment's 12 px machine icon after the title.** Rejected: it takes back the room line 2 gave up.
- **A Legacy row with line 2 holding its chips, its Environment, both chips at its right, or no chip.** Rejected for `matt-board` at its right, with `abandoned` in the tooltip.
- **A pulsing blue dot for an outstanding Send.** Rejected: it would read as the room working.

## Consequences

### DESIGN.md (in one commit with `tokens.css`, DS-2)

- **States** gains a row, live (green): `--live-text` and `--live-fill`, used for a live Environment's dot.
- **Sidebar** rows: the one-line effort row, the State badge, and the Environments' folded dots.
- **The Accessibility floor**'s sub-list of Sidebar exceptions (ADR 0048) gains two entries, each with its accessible name:
  - the folded Environment's dot;
  - the effort's State badge.
  - CHIP-17 is unchanged: it governs waiting only, and waiting stays the Count's.
- **The Count component** gains the row size: `--count-h-row: 16px`, with 12 px text.
- **Tokens the views also need** gains `--badge-dot: 6px` and the 9 px check.

### The pattern rules and the build

- **The folded strip** follows the State badge's rules on its 22 px mark: the check, and the hollow ring.
- **Settled rows** are one line too. A merged one shows the teal check.
- **A broken effort**'s row is its mark (the folder when no Project is known) with the coral badge. "broken" and its error are in the tooltip and the accessible name, and the `broken` chip leaves the row.
- **The daemon reads the Machine kind** through the reach. Main decides whether RCH-8's interface list gains that read. When T3 cannot be reached, the last kind seen holds; with none ever seen, `server`.
- **T3 Code's Linux penguin, Mac mini and Mac Studio** are drawings outside Lucide. DS-9 allows only `ProjectMark`'s Lucide path outside `Icon.tsx`, so main plans the rule change in the pattern contract, as ADR 0048 did.
- **The paired-devices list** keeps `laptop` for "this device".
- **The phone drawer** uses the same rows, with 44 px targets.
- **Seam 2** (VW-5) asserts each in both themes:
  - an effort row is one line, and a folded Environment is one line;
  - each badge's and each dot's accessible name.
- **CONTEXT.md**:
  - **State badge** and **Machine kind** are new;
  - **Project mark** may carry a State badge on its corner.
