---
status: accepted
ticket: decision:04 (mod-delivery)
date: 2026-10-08
amends: 0006 (install and upgrade, harness drift)
---

# The Board copies its Mod on start and verifies the harness with a real-CLI probe

ADR 0008 makes the Mod the Board's only reach into Claude Code. A Mod loads from a folder named in a profile's `settings.json` `env.CLAUDE_CODE_PLUGIN_DIRS`. That value replaces the process env (research 01). Interactive and `--bg` sessions hot-reload the folder when its files change. The Board's own build lives in versioned directories behind `current` (ADR 0006). With the CLI's private files no longer read, the 17b contract check has nothing left to check.

## The decision

- **One stable folder.** The Mod lives in `~/.local/opt/matt-board/mod/`, outside the versioned build directories.
- **The Board syncs it on start.** Each time it starts, the Board copies its own build's Mod into that folder, before it serves any link. It changes only the files that differ, writes each through an atomic rename, removes files that left the Mod, and never touches the `.claude-plugin/types` the engine writes there (Claupit's `syncMod`). Install, upgrade and rollback each end in a Board start, so they carry the Mod with them, and running sessions hot-reload it. The upgrade stays install, then `systemctl --user restart matt-board`.
- **The install script registers the folder.** On every run, the script names the folder in `env.CLAUDE_CODE_PLUGIN_DIRS` of every profile that holds the matt-flow skill (the rule it already uses for skills). It writes each file in place, because profiles share inodes. It keeps every other folder in the value and finds its own entry by path. Where a profile has no value yet, the Board's folder is written alone.
- **Dev and test instances** take their Mod folder from the environment, as they do the state dir and ports. No profile ever names that folder.
- **A link protocol number.** The Mod's hello carries a link protocol number. The Board links only a Mod that speaks its own number. Any other Mod counts as not linked until its session reloads it. An upgrade that leaves the Mod's files unchanged therefore reloads nothing.
- **A session without the Mod** is still reached only by resuming it (ADR 0008). `matt-board open` and `status main-session` still write. When the Board answers and has not heard from that session's Mod, their success line adds a warning to resume the session to load the Mod. When the Board does not answer, they say nothing more.
- **What replaces the contract check:**
  - The Mod reports the session's CLI version on its link, and the harness-unverified banner reads it.
  - A real-CLI probe script launches `claude` in tmux with a throwaway mod and teammate, research 01's setup. It re-checks three behaviours: a send by name wakes an idle teammate, `agent.list` reports it running or idle, and both survive `/clear`. When they pass, it adds the version to the verified list. It runs on demand, as the contract check did.
  - The build runs `claude plugin validate` on the Mod and fails when the validator refuses it.
- **A floor on the verified list.** A CLI older than the oldest verified version is unverified too (mods load from 2.1.287; teammate reach was verified on 2.1.293). The banner never blocks anything.

## Considered options

- **The install script copies the Mod.** Rejected: rollback would need its own Mod step, and the Board and the Mod could drift apart.
- **Profiles name `current/mod` and the symlink flip is the upgrade.** Rejected: nothing verifies that the CLI's watcher notices a symlink flip.
- **Every profile, or only those Claupit registered.** Rejected. Every profile includes scratch and trash profiles. Only Claupit's would miss `~/.claude`, which can run an effort.
- **The Board rewrites profiles' settings on every start.** Rejected: ADR 0006 keeps every reach outside the Board's own directories in the install script.
- **Matching the full build version, or no check.** Rejected. The full version would force a reload in every session on every upgrade. No check would let an incompatible Mod link.
- **No warning, or refusing writes without a linked Mod.** Rejected. With no warning, a Mod-less main is found only at the first room. Refusing breaks ADR 0008's rule that writes work without the Board.
- **Relying on the typed API alone, or on nothing.** Rejected: waking an idle teammate by name and surviving `/clear` are observed behaviours of an early-access API, not documented promises.
- **Refusing to link below the verified floor.** Rejected: ADR 0006 refuses to block efforts over CLI versions.

## Consequences

- ADR 0006's contract-check script and its private-format checks are deleted. Its verified-versions list stays, fed by the probe.
- There is no `--uninstall` in v1. A rollback to a pre-Mod build leaves the folder registered, and the last Mod in it fails open and polls nothing.
- `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1` keeps coming from the process env that sessions start with.
- The link's shape (hello, poll, where the number lives) is room 03's decision. This ADR requires only that the hello carries the protocol number and the CLI version.
