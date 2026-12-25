# Agent Flow

Agent Flow takes an idea to a pull request. It runs grill rooms, writes a spec, cuts tickets and runs lanes as Sub-sessions in T3 Code. It ships as one plugin: the skills, the `agent-flow` daemon and command, and the Board, hosted at board.agent-flow.basalticware.com.

`CONTEXT.md` is the glossary, `DESIGN.md` the look and `docs/adr/` the decisions. Paths under `.scratch/` and ticket numbers cited in these documents point at private working notes that are not in this repo.

## Who can use it today

One person per machine. Today's daemon accepts one Tailscale login only, the one in `~/.config/agent-flow/allowed-login`, and refuses every other. The code still carries Bernardo's tailnet name, in the addresses the Release seeds and in the page. So you can read, build and test it, but an install on another tailnet does not work without changing it.

## Install

There is no package and no marketplace. Each machine installs from a clean clone of this repo with one command, the Release:

```
bun install --frozen-lockfile
bun run release
```

- **The box** is Linux with systemd. **The Mac** is installed the same way, or from the box with `bun run release --on mac`.
- On PATH: Rust (`rust-toolchain.toml` names the version), Bun, git, Tailscale, T3 Code's `t3`, Claude Code and Codex.
- It writes `allowed-login` with the login Tailscale gives the machine. A tagged machine has none: write yours in that file first, alone on a line, or the Release stops before it changes anything.
- The daemon also lets in only the devices listed in `allowed-devices`, which starts empty. The page a refused device gets prints the line to add.
- It builds the binary, installs the plugin in Claude Code and Codex, sets up and restarts the daemon's service, then prints a link that pairs a browser with the daemon.
- `bun run release --dry-run` says what it would write and run, and changes nothing. It needs a binary already built (`cargo build --release`), and stops where the Release would when there is no login to write. `bun run release --rollback` goes back to the Release before.

`scripts/release.ts` opens with every step in full.

## Check

`bun run sweep` runs every check: format, lint, tests, conformance and the browser tests.

## Licence

MIT, in `LICENSE`. Third-party work in this tree and its licences are in `NOTICE`.
