---
status: accepted
ticket: decision:09 (effort agent-flow-2026-12-24, Room 09); accepted on 2026-12-24 (Sends 1 to 4)
date: 2026-12-24
amends: 0029 (the local Release is no longer the only install and upgrade, nor built on each machine), 0034 (a second hand-started workflow; no Release over ssh), 0039 (REL-1, REL-4, REL-6, REL-7 and REL-8, whose new texts are ticket 11's)
---

# One Release, built once on GitHub and signed by the publisher, installs and updates every machine by itself

Every machine used to build Agent Flow from a clean clone, with Rust, a C compiler and Bun. A colleague who installs alone (ADR 0052) has none of them, and a daemon has to update by itself (ADR 0056). There is one Agent Flow, so there is one way to install it, on the publisher's machines too.

## The decision

**Publishing**
- A Release goes out only when the publisher says so. One command raises the version and starts a workflow on a commit of `main`; no push starts it. It is the last moment anyone decides, since every machine then installs the result.
- GitHub's standard runners build it for Linux x64, Linux arm64 and Mac Apple silicon, and each build is run on its own runner. The Linux program runs on Ubuntu 22.04 or later and on distros with an equal or newer glibc.
- The publisher signs it with a key kept off GitHub, and only then is it published on GitHub Releases, where it can no longer change. An agent signs only when asked for that publication.
- Versions are numbers that rise. `--version` also names the commit.
- The command refuses while the live page does not speak the new daemon's protocol (ADR 0056).
- A test Release comes from another branch, is signed too, and is never offered to anyone. It is installed by name, and the machine keeps it until a newer official one is out.

**Installing**
- `curl -fsSL https://github.com/bernardocabral04/agent-flow/releases/latest/download/install.sh | sh`. The script picks the program for the machine, checks its SHA-256 and hands over to it.
- The install steps live in the `agent-flow` program itself, in Rust. They still put the plugin in Claude Code and Codex, from the Release's own directory as a local marketplace, never a public one, so daemon and skills are always one version.
- A machine with no program for it, or with an older system, gets a clear message and nothing is installed.

**Updating**
- Once a day the daemon asks GitHub for the newest Release. The request carries no version, no identifier and nothing of the User's. GitHub sees the address and the time, and the guide says so.
- It checks the signature against the public key it carries, and refuses a program without it.
- It installs when no agent is mid-turn: daemon, command and plugin together. Until then the Board says an Update is waiting.
- A Release that fails its check is rolled back to the last good one, is not tried again, and the Board says so.
- An Update that needs a new yes, for a change on Windows or `sudo`, does not install itself. The Board asks for `agent-flow update`.
- It is on by default on every machine, and a User may turn it off on theirs. The daily question and the Board's notice stay.
- `agent-flow update` installs at once.

**`bun run release`** keeps only the development install under `--prefix`, which touches nothing outside it.

## Considered options

- **Each machine builds.** Rejected: about 1 GB of tools and output, minutes at every Update, and the step most likely to fail with nobody to ask.
- **The publisher's machines keep building, or keep an emergency install from the clone.** Rejected: two ways to install, and the one others use is not the one used daily.
- **A Release at every merge.** Rejected: each merge would reach every machine with nothing to stop it.
- **The install script on the page's domain.** Shorter, but it could fall out of step with the Release.
- **A checksum alone.** Rejected once Updates became automatic: whoever enters the GitHub account would run code on every machine.
- **GitHub's build attestation as the check.** Rejected: it needs a signed-in `gh`, and does not stop someone in the account who starts the workflow.
- **Installing as soon as it is downloaded, or only with no effort open.** The first catches agents mid-turn; the second may never happen.
- **Today's script compiled with Bun.** Less work, but a second program of 81 MB (37 MB compressed) with every Update.
- **A Mac Intel build.** Rejected: T3 Code ships no `t3` command for it.

## Consequences

- **Proven on 2026-12-24:** this account can run GitHub Actions (one whole CI run, on Linux x64). The arm64 and macOS runners are still to be tried; if one of them cannot be used, where its program is built is decided again.
- The signature protects Updates. A first install trusts GitHub.
- A lost or stolen key means a new key, and every machine installs again by hand.
- An open effort may change skills between two turns.
- With GitHub down, no machine can take a new Release. The previous one stays on disk to go back to.
- The Mac program has no paid Apple signature. That one fetched with `curl` runs is proven on the fresh Mac account (ADR 0052).
- The Release steps and their tests move from `scripts/release.ts` to Rust. `--on mac` goes.
- `agent-flow:init` names `agent-flow update` where it names `bun run release`.
- Moving the publisher's machines over, with nothing lost, is ticket 11's.
- **Terms in CONTEXT.md:** **Release** (a published version, no longer a command), **Install** and **Update**.
