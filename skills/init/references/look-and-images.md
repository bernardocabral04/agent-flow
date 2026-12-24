# The look

Read at charting, when the build adds or changes screens (web, mobile, desktop). Lanes inherit a look that rooms decide once, before any screen is prototyped.

## The look tickets

Chart them from what the repo already has:

| The repo has | Chart |
|---|---|
| no `DESIGN.md` at the repo root | a **Design system** ticket. When screens already exist in the code, its brief carries `FROM-CODE: yes`. |
| no brand yet (no logo, or the name still open) | a **Brand** ticket, blocking the Design-system ticket |
| a brand in the code (logo and name settled) and no `DESIGN.md` | a **Brand draft** research ticket, blocking the Design-system ticket, whose brief then carries `BRAND-DRAFT: yes` |

- **Brand and Design system** are prototype-kind experience tickets, run as the Brand and Design-system rooms. Their brief carries `SETTLES: <Brand | Design system>`.
- **The Brand draft** needs no room and none of Bernardo's time. One one-shot helper, which reads the Vendored skill `research`, gets this prompt:

  > Read `<abs path of vendor/mattpocock-skills/research/SKILL.md>` whole and follow it. Read the repo; write `<root>/DESIGN.md` holding only `## Brand (draft)`: each logo file and where it is used, the product name as the UI spells it, the UI text's voice (formality, person, language). Cite the file behind every claim; list every gap or contradiction as open. No further fan-out.

  It resolves with the research file `<root>/DESIGN.md`, as `agent-flow docs main` says.
- **The Design-system ticket blocks every look prototype.** Prototypes and lanes take their look from `DESIGN.md`, which holds no code.
- **Its code side goes to the Foundation ticket that every screen ticket reads, at the tickets step.** That covers the tokens or theme file, the theme wiring, the logo SVG in the app, the favicons and the app icons.
- **A lane's contract** is `DESIGN.md` and the tokens file. An image only chooses a direction.
