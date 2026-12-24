---
status: accepted
ticket: decision:11 (effort agent-flow-2026-12-24, Room 11); accepted on 2026-12-24 (Sends 1 and 2)
date: 2026-12-24
amends: 0034 (the idle budget no longer decides an Update on a machine), 0039 (REL-1 and REL-3 to REL-8), 0040 (EXE-4, CUT-1 to CUT-3; the `cutover` verb goes), 0005 (what the list of Allowed devices starts with), 0032 (the Cutover's command is gone)
---

# The machine describes itself, the config keeps only the user's choices, one list of prerequisites guards every install, and an Update goes back only when the daemon does not work

The Release knew two machines by name. It wrote their addresses from constants, took T3's address once and never again, stopped at the first missing program, some of them after it had already changed things, and went back to the last good version when the daemon used more memory or CPU than those two machines had shown. None of that serves a machine nobody has seen (ADR 0052) that updates by itself (ADR 0058).

Nothing here has been run.

## The decision

**The config keeps choices only.**
- `config.json` holds `serve_url` (the Way in, ADR 0057) and, only when the User set them, automatic Updates turned off and a fixed `t3_address`.
- The daemon reads T3's address from the runtime file T3 writes, each time it connects. A `t3_address` in the config wins: a machine whose "Open in T3" links must work from other devices needs its tailnet address there.
- An Update never writes the config. A missing key takes its default, except `serve_url`, without which the daemon does not start (ADR 0057). An unknown key is a warning, not a refusal, so an older version still starts after going back.

**No machine is known by name.** The code knows systems (Linux, WSL, macOS) and Ways in.
- The Install asks about the tailnet only when it finds Tailscale connected; otherwise, and by default, the Way in is localhost. One command changes it later.
- On a tailnet it serves the daemon under the machine's own name. A `serve_url` that is another name, such as a Tailscale Service, is only checked.
- The list of Allowed devices then starts with this computer alone. The others are added as today, from the line the refusal prints.

**One list of Prerequisites**, read by the Install, an Update, `agent-flow check` and `agent-flow:init`, with the same words.
- Each is an error or a warning. All misses are shown at once, each with what to do.
- The order: the system (a program for it, systemd, WSL, `git`, the ports), then T3, then what only a running T3 shows (a harness, signed in), then GitHub.
- Errors: no program for the system, systemd or WSL missing or too old, a port taken, T3 below 0.1.17, no harness. Warnings: `gh` not signed in, `idleCompaction` on. `gh` becomes an error at an effort's start (ADR 0055).
- The Install puts in T3 and its service by itself, through T3's own installer. T3's Welcome page installs and signs in Claude Code or Codex. For `git` and `gh` the Install shows the command. It never updates a T3 that is already there, since that cuts agents mid-turn; it shows the command.
- Nothing of Agent Flow is written until the errors are gone.

**A yes.** Changes to Windows and `sudo` steps (ADR 0054) need one. With no terminal, as when an agent runs the Install, it stops there and prints the changes by name and the command that accepts them, which the agent runs only after the user agrees.

**What fails an Update.** Only a daemon that does not work: it has 3 minutes to answer at the new version, and must then stay up for one more. T3 not answering counts only when it answered before. Memory and CPU are held before publishing, by the workflow's tests and by test Releases, which keep today's measure. An Update whose version needs something the machine lacks waits, and the Board says why; that is no failure.

**The publisher's two machines** run the same install command once. It recognises the old install and keeps the address, the pairings, the Allowed devices and login, the keys and the efforts. The Mac moves before the merge, on a test Release; the box moves after it, on the first official one, since the open efforts run there.

**The `cutover` verb goes**, with `mac_host` and `matt_board_repo`. Legacy efforts still open.

## Considered options

- **Every value written to the config, kept or corrected at each Update.** Rejected: T3 moves its port when its own is taken, and a written copy goes stale; correcting it blurs what is the User's.
- **Never asking about the tailnet, or using it whenever it is found.** Rejected: the first makes people pair twice, the second opens the daemon to a network, perhaps a company's, that nobody chose.
- **Installing the harnesses, `git` and `gh` too.** Rejected: four third-party installers to keep up with, one of them needing `sudo` and differing by distro.
- **Installing nothing.** Rejected: T3 must be there at the right version, as a service, on the right port.
- **Today's budget on every machine, or a wider one.** Rejected: the first refuses good versions on slow laptops, for good; the second rests on numbers nobody measured.
- **A separate `doctor` command.** Rejected: two commands to explain, and an effort's start would see half.
- **Only a terminal may install, or going ahead without one.** Rejected: the first stops agents from installing, the second changes Windows with nobody's yes.
- **Every device of the User's login allowed at once, or none.** Rejected: the first lets in forgotten devices, the second greets the User with a refusal.
- **Both machines moved before the merge, or both after.** Rejected: the first risks the open efforts, the second leaves the move over an old install unproven until it is published.
- **`cutover` only hidden from the help.** Rejected: code and config nobody uses.

## Consequences

- The daemon depends on T3's runtime file, which is T3's own and may change. The Release already read it on the Mac.
- Too much memory that shows only on a user's machine no longer stops an Update. On Linux the service stays capped at 64 MB; on a Mac nothing caps it.
- Nothing makes an agent ask before it runs the command that accepts the changes. An agent with full access could make them directly anyway.
- `agent-flow check` takes seconds, not an instant.
- After an Update passes, only the current, previous and last good versions stay on disk.
- PATH entries the service cannot carry are left out and named, instead of stopping the Install.
- A first Install that fails leaves the daemon stopped and the files in place. Running it again goes on from there.
- Left to the spec: the names of the flags and of the command that changes the Way in, how the ports are tested from Windows and the program that holds one is named, and how the steps survive the daemon's own restart.
- **Pattern contract.** New and retired rows:

  | ID | Rule | Example | Check |
  |---|---|---|---|
  | REL-1 | Superseded by REL-10. | none | retired |
  | REL-3 | Superseded by RS-10. | none | retired |
  | REL-4 | Superseded by REL-11. | none | retired |
  | REL-5 | Superseded by REL-12. | none | retired |
  | REL-6 | Superseded by REL-13. | none | retired |
  | REL-7 | Superseded by REL-11. | none | retired |
  | REL-8 | Superseded by REL-14. | none | retired |
  | REL-10 | An Install and an Update are one ordered list, `STEPS` in `crates/cli/src/install/mod.rs`, each `{ id, run }`: prerequisites, tree, plugins, command and services, Re-read rule, Way in, config, restart and check, Pairing link (an Install only). They run from the new Release's own program, stop at the first failure with VRB-2's one line, `agent-flow <verb>: <step id>: <reason>`, and exit 1. Nothing of Agent Flow is written before the prerequisites pass. `--dry-run` changes nothing and prints each write it would make. `bun run release` (`scripts/release.ts`) only builds a dev program and runs its Install as a test Instance under `--prefix`. A new step is added to `STEPS` and nowhere else. | none (`crates/cli/src/install/mod.rs`) | review |
  | REL-11 | A Release has a number that only rises. It is built once by GitHub's workflow from the files git carries at one commit, signed by the publisher, and published only by `scripts/publish-release.ts`. It reaches a machine only through that machine's own Install or Update, never over ssh. An Update checks the signature before it runs or unpacks anything; a program without a good one is refused. A Release's directory is never rewritten: when it exists, the tree step checks it and skips. `current` and `previous` flip by atomic symlink rename. After a passed Update the directories that `current`, `previous` and `verified` do not name are removed. A version of the form `<workspace version>-<commit>` is older than every numbered one. | none (`scripts/publish-release.ts`, `crates/cli/src/install/tree.rs`) | review |
  | REL-12 | Outside its own directories an Install or an Update writes only: the plugin in each harness it finds (Claude Code at user scope, Codex through `codex plugin add`); the command; the daemon's unit or LaunchAgent; one `@` line in `~/.claude/CLAUDE.md` and the agent-flow marked blocks in `~/.codex/AGENTS.md`, each replaced in place and never duplicated, leaving every other byte as it was; T3 Code, when absent, and its service; `tailscale serve` for the machine's own name, when the Way in is a tailnet; and, after a yes, the Windows changes and the `sudo` steps of ADR 0054 and the Codex permission of ADR 0055. A yes names each change. With no terminal the Install stops at the first change that needs one and prints the changes and the command that accepts them. The update unit never asks: an Update that needs a yes waits until `agent-flow update` asks for it. The config and the Allowed lists are written only when absent, and an Update never writes them. A `serve_url` that is not the machine's own name is only checked. | none (`crates/cli/src/install/mod.rs`) | review |
  | REL-13 | An Update fails only when the daemon does not work: it does not answer `agent-flow check`'s own-daemon checks at the new version within 3 minutes of the restart, or its process does not then stay the same one for 1 minute. T3 not answering counts only when it answered before the Update. Memory and CPU never fail a published Release on a machine. They are held before it is published: by RS-9 in the workflow, and by a test Release, whose Install or Update also waits until the daemon is calm (five 2 s CPU readings in a row under 1 %, for at most 60 s) and measures it once against ADR 0034's idle budget. On a failure `current` goes back to `verified`, the daemon restarts, the plugin returns to that version, and the failed Release is not tried again. Only a passed Update moves `verified`. A first Install has nothing to go back to: it stops the daemon and says so. Each time is a named `const` (RS-8). | none (`crates/cli/src/install/restart.rs`) | review |
  | REL-14 | Installs and Updates are tested in Seam 1 (`crates/cli/tests/seam1/install.rs`) through the built binary, over a test Instance with every program faked (EXE-6). The tests assert the files written, a second run's `unchanged` lines, the marked line and blocks kept single, a hand-edited config kept, an install made by the old Release kept whole, a refused signature, a change that needs a yes left undone without one, and the return to `verified` after a failed check. | none (`crates/cli/tests/seam1/install.rs`) | review |
  | REL-15 | What a machine needs is one ordered list, `PREREQUISITES` in `crates/cli/src/prerequisites.rs`, each `{ id, level, applies, look }`: whether it is an error or a warning, the systems and Ways in it applies to, and a read-only look that answers met or missed, with one line saying what is missing and one saying what to do. The Install, an Update, `agent-flow check` and `agent-flow:init` all read it, and none looks at a machine by itself. Every miss is reported at once, except those that cannot be looked at until an earlier one is met. An error stops an Install and an effort's start, and leaves an Update waiting; a warning stops nothing. | none (`crates/cli/src/prerequisites.rs`) | review |
  | HRN-6 | No skill, Harness file or code fixes a provider instance's name or a model id, or reads a driver, a provider or a Pool out of an instance's name; two names' common suffix may only break a tie between ready instances. The launcher asks T3 for its instances and their models at each launch and uses an id exactly as T3 lists it (ADR 0055). | none (`harness/claude-t3.md`) | review |
  | EXE-4 | Retired with the `cutover` verb and `--on mac` (ADR 0060): nothing runs a command on another machine. | none | retired |
  | CUT-1 | Retired with the `cutover` verb (ADR 0060). | none | retired |
  | CUT-2 | Retired with the `cutover` verb (ADR 0060). | none | retired |
  | CUT-3 | Retired with the `cutover` verb (ADR 0060). | none | retired |

  Rows whose text changes:

  - REL-2: the one writer is `put_file`, in Rust; the rest stands.
  - RCH-2, RCH-10: the reach also reads T3's provider instances from the server config: each one's id, driver, whether it is enabled and signed in, and its models, followed live, with the read scope it has.
  - PSH-2, PSH-4 to PSH-7, SW-4: Pushover, its keys and fakes, and the Normal and Emergency levels go. An alarm's push is still built only from the effort's title, the reason and the link.
  - EXE-1: a program is a bare name on the PATH, or an absolute path the `Instance` names. The Windows `tailscale.exe` sits in a folder with a space, which the daemon's PATH leaves out (ADR 0054).
  - EXE-3, EXE-6: their lists of programs lose `ssh` and `bun` and gain what the Install runs.
  - SCR-2, SCR-4: lose the mentions of REL-1, `remote` and `ssh`.

  Offenders today:

  - `scripts/release.ts`, `scripts/release.test.ts`, `scripts/release/` and `scripts/fixtures/release/`: every retired REL rule. The steps, the two machines (`Machine`, `SERVE_URLS`, `boxT3Address`, `MAC_CLONE`), `--on mac`, both harness CLIs mandatory, the PATH refusal, the idle budget as a reason to go back.
  - `crates/store/src/instance.rs`: `t3_address` required, unknown config keys refused, `mac_host`, `matt_board_repo`, `pushover.conf`, `PUSHOVER_ENDPOINT`.
  - `crates/t3/src/client.rs`: does not read T3's instances, and takes the provider from an instance's name.
  - `crates/cli/src/verbs/check.rs`: three checks of its own. `start.rs` and `harness.rs`: read the harness from an instance's name, and `harness.rs` fixes `openai/` ids.
  - `crates/cli/src/verbs/cutover.rs`, `crates/cli/src/programs/ssh.rs` and `bun.rs`, `crates/cli/tests/seam1/cutover.rs`, and the verb's entries in `main.rs`, `verbs.rs`, `docs.rs` and Seam 1's `skeleton.rs`.
  - `crates/cli/src/verbs/pushover.rs`, `crates/daemon/src/push/pushover.rs`, `crates/compiler/src/pushes.rs`, `crates/cli/tests/seam1/pushes.rs` and its fakes: the retired push service.
  - `crates/exec`: runs only a bare name.
  - `scripts/lib/exec.ts`: `remote`, with its tests, once nothing uses it.
  - `crates/cli/tests/seam1/support/programs.rs` and `test/fakes/`: fake `ssh` and `bun`, and lack `claude`, `codex` and the Windows programs.
  - `harness/claude-t3.md`, `harness/codex-t3.md`, `skills/init/SKILL.md`: instance names by Pool, fixed model ids, and `bun run release` as the fix for a version that differs.
  - Citations of retired rules to update: `crates/schema/src/version.rs`, `crates/daemon/src/lib.rs`, `crates/store/src/lookup.rs`, `README.md`, and the samples under `scripts/fixtures/conformance/`, which only quote the old script.
- **Term in CONTEXT.md:** new, **Prerequisite**.
