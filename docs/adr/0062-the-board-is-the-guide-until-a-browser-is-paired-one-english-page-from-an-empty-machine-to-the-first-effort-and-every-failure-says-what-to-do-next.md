---
status: accepted
ticket: decision:12 (effort agent-flow-2026-12-24, Room 12); accepted on 2026-12-24 (Sends 1 and 2)
date: 2026-12-24
amends: 0060 (at a terminal the Install waits for two of the misses that otherwise stop it; REL-15's text), 0034 (what "Pair another device" offers on localhost)
---

# The Board is the guide until a browser is paired: one English page from an empty machine to the first effort, and every failure says what to do next

A colleague installs alone (ADR 0052), across PowerShell, Ubuntu, T3 Code and a browser. Nobody is there to say which window comes next. Today the README is written for whoever builds from the source, and a Board with no Environment shows one line.

The prototype is `ROOM-12-PROTOTYPE.html` v1, on the throwaway branch `proto/colleague-install-room-12` (local). Variant A of each scene is the one accepted. Nothing in it ran on Windows: the terminal, T3's screens and the browsers' prompts are drawings made from docs, source and research 15.

## The decision

**One address.** `agent-flow.basalticware.com`, in a browser with nothing paired, is the guide: one whole page, opened on the browser's own system, every command with a copy button. Once paired, the same address is the Board. "I have a pairing link" is always at hand. The README only points there.

**The order.** Each step names the window it happens in.

| Step | Where | Windows | Linux | Mac |
|---|---|---|---|---|
| Put Ubuntu on Windows | PowerShell, as administrator | 1 | | |
| Install Agent Flow | Ubuntu, or a terminal | 2 | 1 | 1 |
| Sign in to Claude Code or Codex | the browser, on T3's Welcome page | 3 | 2 | 2 |
| Say yes to the changes | the same terminal | 4 | 3 | |
| Pair this browser | Chrome, Edge or Firefox | 5 | 4 | 3 |
| Restart Ubuntu, once (`wsl --shutdown`) | PowerShell | 6 | | |
| Start the first effort | T3 Code | 7 | 5 | 4 |

- Before the steps, the page lists what the User needs, and on Windows the request to send to a company, ready to copy.
- After them it says what earlier decisions owe the User: whom they trust and what the page's host sees (ADR 0056), the daily request to GitHub (ADR 0058), lock instead of signing out (ADR 0054), no shared computer (ADR 0057), the tailnet, and that Windows is unproven until the pilot is done (ADR 0052).
- On Windows the T3 Code to use is the one in Ubuntu, opened in the browser from the link the Install prints; `t3 pair` prints another. The guide offers T3's Windows app as its client only once someone has proven it.

**Language.** The guide and the terminal are in English, like the Board's fixed words (ADR 0053).

**The Install's words.**
- It shows every miss at once, each with what to do, and says that nothing of Agent Flow was installed yet. The same command always goes on from where it stopped.
- **At a terminal it waits for two things instead of stopping:** a harness signed in, for which it prints T3's link, and a T3 Code app that holds the place of T3's service, which it asks the User to quit or to turn off for WSL. Ctrl+C stops the wait. Every other error stops it, and with no terminal these two do too.
- When a company's policy refuses a change, it prints the text to send them.
- It ends on the pairing link and, on Windows, the one restart left to do.

**Pairing on localhost.**
- The page first shows a drawing of that browser's own prompt and what to choose, Firefox's Remember box included. Only a press of Continue makes the first call, which opens the prompt.
- A refusal has a screen that says how to undo it and, since the page cannot tell a person's refusal from a company's block, the request to send as well. The pairing link is not used up.
- Safari has a screen with the link to copy into another browser. A daemon that does not answer has one that names `agent-flow check` and, on Windows, asks whether Ubuntu is running.

**The Board with an Environment and no effort** shows three steps: sign in to GitHub, open the repo in T3 Code with Full access, send the idea (the command for Claude or for Codex).

**Updates and versions.** Only what needs the User goes to the top of home: an Update that needs a yes or a Prerequisite, and a daemon behind the page or too old for it. Every case, with an Update waiting for agents, one that failed and went back, and one on offer with automatic Updates off, is in the Environment's panel. None is pushed. A tab older than its daemon shows a strip with Reload. A link that names no Environment opens the Environment list with a line that says so.

**"Pair another device" on localhost** gives a link for another browser on the same computer, with no QR code, and says below what a phone or another computer needs: a tailnet, and the command that changes the Way in. On a tailnet it stays as it is, QR code included.

## Considered options

- **The guide in the README, with a button on the empty Board.** It is corrected by a commit alone. Rejected: a second place to read, and the empty Board would teach nothing.
- **One step at a time.** Rejected: nobody sees what comes next, or can read it all before asking a company.
- **Restarting Ubuntu before pairing.** Rejected: the Install's link is lost. Paired first, the Board shows the computer go and come back.
- **The guide in English and Portuguese.** Rejected: two texts to keep, and the terminal, T3 and the browsers speak English. Reopen it when a colleague is not at ease in English.
- **Stopping at the harness, and running the command again.** Rejected: every new machine meets that pause.
- **The explanation and the browser's prompt together.** Rejected: the prompt looks like a security alert, and three dismissals in Chrome or Edge count as a refusal.
- **One line on the empty Board**, which leaves out GitHub and the repo, or **a form that starts an effort**, a new function of the Board and the daemon. Reopen the form if starting from the Board is wanted for every effort.
- **Shorter failures with a link to the guide.** Rejected: one more place to get lost.
- **Updates only on the Environment's line, or in a strip on every page.** Rejected: a yes could wait for weeks, or people stop reading the strip.
- **"Pair another device" with no word on a tailnet.** Rejected: it would read as impossible.

## Consequences

- REL-15 (ADR 0060) must say so: at a terminal the Install waits for a missing harness and for a T3 app in the service's place. The rest of the rule stands.
- Correcting the guide means publishing the page. It must not describe a Release that is not out.
- These screens say "computer" to someone who is starting; the glossary's Environment stands.
- Left to the spec: the final command names and flags (the prototype's are placeholders), and how the Install, itself fed through a pipe, reads the User's answers.
- **To check before publishing:** in each browser, the steps that undo a refusal, which were written from memory; on Windows, that the T3 link opens from the terminal and leads to its Welcome page.
- The guide ends with three more parts, whose content ADR 0061 decides: a new computer, asking for help and leaving. They follow the rules above (English, what happens, what to do, a yes that names each change). The prototype does not draw them, and their exact words are left to the spec.
