---
status: accepted
ticket: decision:17 (effort agent-flow-2026-12-24, Room 17); accepted on 2026-12-24 (Sends 1 and 2)
date: 2026-12-24
---

# Leaving takes away what gives access and keeps the efforts, nothing moves to a new computer, and help is a public issue with a report made only of safe facts

A colleague installs alone (ADR 0052). They must also be able to leave alone, change computer alone, and ask for help without publishing something private: the publisher's repo is public, and the daemon's log names efforts, whose names carry the project's.

Nothing here has been run.

## The decision

**Leaving**
- One command, `agent-flow uninstall`, shows what goes and what stays, then asks for a yes. With no terminal it stops there and prints the command that accepts, as the Install does (ADR 0060).
- **Goes:** everything that is only Agent Flow's (the daemon and its service, the plugin in each harness, the command, its lines in the harnesses' global instructions, the Codex permission of ADR 0055, the programs on disk, the machine's own address served on a tailnet), and everything that gives access: secrets, pairings, keys, and its access to T3, which T3 is told to revoke.
- **Stays:** the efforts' history, unless the User asks the same command to delete it too. Installing again brings the efforts back; browsers pair again.
- **Never touched:** T3 Code, its service and its conversations; the repos, with their branches, worktrees and notes; `git`, `gh` and the harnesses. The command names T3's own way to uninstall. On Linux, linger stays, since T3's service needs it.
- **The Windows changes** (the task that starts WSL and the line in `.wslconfig`) have a question of their own, which says that without them T3 in WSL stops again when idle. Only what the Install wrote and nobody changed since is undone.
- **An open effort does not stop it.** The command names the open efforts and the agents mid-turn, and says what happens to them. It marks none as abandoned.
- It works with the daemon stopped or broken, and running it again after a failure goes on from there.
- On each paired browser the machine then shows as an Offline environment until the User removes it there. The command says so.

**A new computer**
- Nothing moves by itself. An effort lives in one Environment for life (ADR 0031), and its history stays on the old machine.
- The guide says: finish what can be finished, install on the new one, pair, uninstall from the old one. To go on with unfinished work: push its branch, copy its folder of notes, and ask on the new computer for a new effort that starts from them.
- A whole copy of a disk or of a distro is the same Environment. The guide says never to run both at once.

**A problem `agent-flow check` does not explain**
- One command shows a Problem report, and sends nothing. It is built from facts chosen as safe: versions, the system, which Way in (never its address), what `check` finds, whether the services run, and the last errors as their time and the program's own fixed sentence.
- It never holds the name of a project, effort, repo, person or machine, a path, an address, the text of a Card or a conversation, or a secret.
- Problems go to the public repo's issues. The form warns that anyone can read them and lists what must not be there. A security flaw goes through GitHub's private reporting instead.
- An agent may write an issue, but publishes it only after the User has read the exact text and said yes. None opens one on its own.

**What the guide promises**
- The publisher answers when they can, with no deadline. Only the newest Release gets fixes.
- The Board depends on the page the publisher hosts. The code is open, under MIT, for whoever wants to go on without them.

## Considered options

- **Only a list of steps in the guide to uninstall.** Rejected: the Install writes in places its user never saw.
- **Uninstalling T3 too, or leaving the Windows changes with only a note.** Rejected: T3 holds conversations and projects that are not ours, and the Windows changes are ours to undo.
- **Keeping everything, or deleting everything.** Rejected: a forgotten secret is only a risk and is quickly made again; history is not.
- **Refusing while an effort is open.** Rejected: one forgotten effort would hold the machine.
- **Exporting the history to the new computer.** Rejected: what matters is in the repo already. Reopen it if someone needs the history there.
- **The daemon's log with the names cleaned out.** Rejected: cleaning can miss something; choosing cannot add it. The cost is that a report may not be enough, and more has to be asked.
- **Only `check`'s output.** Rejected: it says nothing when everything passes.
- **Security flaws in public issues, or everything sent to the publisher in private.** Rejected: the first exposes every machine before a fix, the second helps nobody else.
- **An agent publishing when asked, or never.** Rejected: an agent knows the private project, and a public issue cannot be taken back; reading a short text costs little.
- **A deadline for answers, or no promise.** Rejected: one person cannot keep the first, and the second leaves the user guessing.

## Consequences

- The daemon's errors need a fixed sentence apart from their details, or the report cannot quote them.
- The Install must record what it wrote on Windows, to know what it may undo.
- GitHub's private reporting is off in the repo today. Turning it on is the publisher's own act.
- The report command's name is the spec's; the exact words are ticket 12's.
- **Terms in CONTEXT.md:** new, **Uninstall** and **Problem report**.
