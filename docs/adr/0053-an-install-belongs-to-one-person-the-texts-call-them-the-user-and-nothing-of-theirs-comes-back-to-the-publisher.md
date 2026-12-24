---
status: accepted
ticket: decision:06 (effort agent-flow-2026-12-24, Room 06)
date: 2026-12-24
amends: 0005 (its Allowed login is the User's), 0031 and 0034 (their "only Bernardo" is the User of each Environment), 0009 and 0030 (the heading of a Send and of an answer), 0024 (the language rooms speak), 0051 (its "the person" is the User), by reference; their text is unchanged
---

# An install belongs to one person, the texts call them the user, and nothing of theirs comes back to the publisher

Agent Flow was written for one named person. The texts its agents read say "Bernardo" about 90 times, and every answer from the Board reaches an agent as his. On a colleague's machine that names the wrong person, and an agent may doubt whose yes counts.

## The decision

- **One person per machine: the User.** They may have several machines. Only they answer, consent and merge in their efforts. This rules out two accounts on one computer, a team's shared Board, and answering or consenting in someone else's effort. Teamwork happens on the PR.
- **Every text calls them "the user" and "they"**, the same on every install, the publisher's own included. A Send and an ask's answer are headed `from the user on the Board`. People who use what an effort builds are "the product's users". In a language that marks gender, an agent avoids marking it until the User shows how.
- **What an effort writes in a repo does not say who decided**: the decision, the ticket and the date only. A repo that already names its deciders keeps its convention.
- **Cards and asks are in the language the User writes to the agent in**, unless their own global instructions name another. Main settles it when the effort opens and passes it to every room; the User changes it by telling main, for the Cards that follow. The fixed words of the Board and of pushes stay English (ADR 0024); a Card's title inside a push keeps the Card's language.
- **Files in the repo, commits and the PR are in the repo's language**, or English when it is empty or mixed.
- **The publisher keeps** the name Agent Flow and its logo, the copyright, the plugin's author line, the repo and the domain `agent-flow.basalticware.com`. Efforts, answers, secrets and config are the User's.
- **Agent Flow sends the publisher nothing by itself**: no usage figures, no error reports, no notice of an install.

## Considered options

- **One person per system account.** Rejected: the daemon's ports are fixed, and no colleague is known to share a computer.
- **The person's own name, put in at install.** Rejected: the texts would differ on every machine and be rewritten at each update, and the glossary would still need a neutral term.
- **"The owner".** Rejected: it collides with owned files and with whoever owns a ticket. "The user" is what the Vendored skills and T3's own sender note already say.
- **A language setting at install.** Rejected: the colleague would configure what their first message already shows.
- **A rule that a changed copy takes another name and logo.** Not needed while colleagues install the published version unchanged.
- **Error reports a User may turn on.** Rejected: to a colleague the publisher is a third party.

## Consequences

- Changed in this effort: every text an agent reads (skills, Harness files, `references/gates.md`, the command's docs, strings the code writes), `CONTEXT.md`, `DESIGN.md` and `docs/agents/`. Earlier ADRs, tests that do not depend on those strings, and code comments nobody is otherwise editing stay as they are.
- The heading and the skills that match it change together. Agents still accept the old heading in an effort under way when its machine updates.
- Every room's brief gains the language of its Cards.
- The publisher learns of a problem only when a User reports it.
- The page's host still sees requests for the page, as any site's does, but never a Card, an answer or a secret.
- How the daemon recognises the User without Tailscale is ticket 14's.
