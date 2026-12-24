---
status: accepted
ticket: decision:22 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Send 1 answered 1.1 to 1.6; Resolution card R accepted in Send 2)
date: 2026-12-11
amends: 0038 (seven crates, RS-1 superseded by RS-16; RCH-1 superseded by RCH-8; new rows RCH-9, areas EXE, CUT and SCR; conformance check C7; SCOPE's scripts glob widened)
---

# Pattern rules for process adapters, the cutover verb, the repo's scripts, and T3 thread create and read

The spec's gate review found code that no row of ADR 0038's contract covers, beyond room 21's five modules:
- the programs the binary runs: `gh` for the PR watch, `tailscale` for the Funnel check and the whois fallback, `t3 auth session issue` for the T3 token, and the `cutover` verb's `systemctl`, `tailscale`, `gh` and `ssh mac`;
- the shape of the repo's Bun scripts;
- RCH-1's `T3Client`, which had no thread create or read, although `harness verify` and `start` need both.

This ADR adds the rows.

Facts read for this room on 2026-12-11:
- **matt-board's prior art.**
  - `server/src/pr/gh.ts` runs `gh pr view <url> --json state,mergedAt` with no shell and a 30 s timeout, and turns a failure into one line that is shown nowhere.
  - `server/src/startup/funnel-check.ts` fails closed on a live instance, and only warns on a dev or test one.
  - `test/fixture/bin/gh` is a stub on PATH, configured by JSON, that logs each argv.
- **T3 v0.1.15's contracts.**
  - `orchestration.launchThread` takes `projectId`, an optional `threadId`, a model, a title and an optional `initialMessage`.
  - `projects.mutate` with `project.create` needs only `orchestration:operate`.
  - `orchestration.getThreadProjection` reads a thread once.
  - `t3 auth session issue --scope … --ttl … --json` prints the bearer token on stdout.

## The decision

- **Seven crates.** A seventh crate, `exec`, holds the one process runner, with a sync and an async form, and the one `ExecError`. It depends on no workspace crate and is used only by `t3`, `daemon` and `cli`, so RCH-5's token never leaves `t3`. RS-16 supersedes RS-1 (room answer 1.1 A).
- **Process calls.**
  - A bare program name found on PATH, each argument one argv element, no shell, null stdin, and a named timeout. The child is killed at the timeout or when dropped.
  - A failure is one line headed by the program, and it never quotes stdout.
  - Each program has one adapter module in the crate that calls it, which parses JSON where the program offers it.
  - A remote command runs only through a quoting `ssh::remote`.
- **Failures in the daemon** are logged and retried.
  - A failed PR check is kept as one line on the effort's PR row, `PR check failed: <reason>`, until the next success (room answer 1.2 B).
  - A failed token issue is the T3 reach not answering.
  - Only the Funnel check at start stops a live daemon.
- **Seam 1 fakes every program.** The fixture's `bin` is the whole PATH, so a missing fake can never reach a real program. One Bun fake, `test/fakes/fake.ts`, answers for `gh`, `tailscale`, `systemctl`, `ssh` and `t3`.
- **`agent-flow cutover`** runs one code step per call, from one ordered `CUTOVER_STEPS` list.
  - Each step is idempotent and runs in order. It never reads stdin and has no `--yes`.
  - Main runs a hard step only after Bernardo answers that step's Consent ask (room answer 1.3 A).
- **C7** bans process calls outside `crates/exec/` and `scripts/lib/exec.ts`, with an empty ledger (room answer 1.4 A).
- **T3 thread create and read.** RCH-8 supersedes RCH-1 (room answer 1.5 A).
  - `create_thread` finds or creates the project, then calls `launchThread` with the caller's `ThreadId` and the first message in one call.
  - `read_thread` is one `getThreadProjection`.
  - The token carries only `orchestration:read` and `orchestration:operate`.
- **The operate log.** RCH-9 makes it write-ahead: the daemon mints the id and logs it before creating the thread. `start` never dispatches.
- **The scripts share one shape** (room answer 1.6 A):
  - `main(argv, io)` with `runMain`;
  - exits 0, 1 and 2, and one stderr line on failure;
  - shared code only in `scripts/lib/`;
  - in-process tests with no network;
  - a check is one `CHECKS` entry, an empty ledger, and a good and a bad sample.

## The rows

| ID | Rule | Example | Check | Planned |
|---|---|---|---|---|
| RS-1 | Superseded by RS-16. | none | retired | |
| RS-16 | The workspace has seven crates under `crates/`: `schema`, `compiler`, `store`, `t3`, `exec`, `daemon` and `cli` (the `agent-flow` binary). A crate depends only on crates before it in schema ← compiler ← store ← daemon ← cli. `t3` depends only on `schema` and `exec`, and is used only by `daemon`. `exec` depends on no crate of the workspace and is used only by `t3`, `daemon` and `cli`. `compiler` does no IO: no `std::fs`, `std::net`, `std::process` or tokio. | none | review | Cargo.toml, crates/exec/Cargo.toml |
| RCH-1 | Superseded by RCH-8. | none | retired | |
| RCH-8 | The T3 reach is `crates/t3`, and its interface is `T3Client` (`crates/t3/src/client.rs`): connect; the shell subscription (threads and their status); a thread subscription; `create_thread(CreateThread { thread, repo_root, instance, model, title, first_message })`, which finds the T3 project rooted at `repo_root`, creates it with `projects.mutate` (`project.create`) when there is none, then calls `orchestration.launchThread` with the caller's `ThreadId` and `first_message` as its initial message; `read_thread(thread)`, one `orchestration.getThreadProjection`; `dispatch(thread, text)`; and archive. The daemon's token carries only `orchestration:read` and `orchestration:operate`. No other crate names a T3 method or a T3 wire type. | none | review | crates/t3/src/client.rs |
| RCH-9 | Operate requests (create, dispatch, read, archive) reach the daemon only over its local socket, from `harness verify` and `start`; the API has none. The daemon mints the `ThreadId`, appends it to the operate log (`crates/store/src/operate_log.rs`), then calls `create_thread`, and refuses to dispatch to, read or archive a thread that log does not hold. `start` sends one create request whose `first_message` is `/agent-flow:init <arguments>`, and never a dispatch. A verification prompt is built by `dispatch_text` (`VERIFY · …`, RCH-4). | none | review | crates/daemon/src/operate.rs |
| EXE-1 | Every outside program is run through `crates/exec`: a `Call { program, args, timeout, stdin }`, run by `exec::run_blocking(&Call)` in a verb or `exec::run(&Call).await` in `daemon` and `t3`. The program is a bare name found on the PATH the process started with, and each argument is one element of `args`: there is no shell and no `sh -c`. stdin is null unless the `Call` carries bytes, so no program can prompt. The child is killed at its timeout and when its future is dropped. | none | C7 | crates/exec/src/lib.rs |
| EXE-2 | A failure is one `ExecError` (RS-5), displayed on one line headed by the program: `gh: not found on PATH`, `gh: no answer within 30 s`, `gh: exited 1: <stderr's first line, at most 200 characters>`, `gh: unreadable output (<what>)`. No line ever quotes stdout, so a token printed by `t3 auth session issue` never reaches a log, a refusal or a Record. stdout above 1 MB is unreadable output. | none | review | crates/exec/src/error.rs |
| EXE-3 | An adapter is one module per program, in the crate that calls it: `crates/daemon/src/programs/gh.rs` and `tailscale.rs`, `crates/t3/src/auth.rs`, and `crates/cli/src/programs/systemctl.rs`, `tailscale.rs`, `gh.rs` and `ssh.rs`. It has one typed function per use (`pr_state(url) -> Result<PrState, ExecError>`), and its timeout is a named `const Duration` there (RS-8). It asks for JSON where the program offers it (`--json`) and parses it into a serde type that ignores unknown fields; it reads human output only where no JSON exists, and then one word or one line (`systemctl show -p ActiveState --value`). It sets the program's non-interactive switch (`GH_PROMPT_DISABLED=1`, `ssh -o BatchMode=yes`). | none | review | crates/daemon/src/programs/gh.rs |
| EXE-4 | A command on another machine runs only through `ssh::remote(host, &[args])` (`crates/cli/src/programs/ssh.rs`; `remote` in `scripts/lib/exec.ts` for the Release), which shell-quotes each argument into the one remote command string. The host is a name from the `Instance`'s config (`mac`), never typed into a step. | none | review | crates/cli/src/programs/ssh.rs |
| EXE-5 | A daemon adapter's failure is logged once through `tracing` at warn and never stops the daemon, with one exception. A failed PR check is kept as one line beside the display state, served on the effort's PR as `checkFailed` and drawn as plain text on its PR row (`PR check failed: <ExecError line>`); the next success clears it, and the check runs again at its next deadline. A failed `t3 auth session issue` is the T3 reach not answering (RCH-6), and `agent-flow check` prints its line. The one exception is the Funnel check at start (ADR 0005): on a live instance it fails closed (`agent-flow daemon: <line>`, exit 1); on a test instance it warns and starts. | none | review | crates/daemon/src/pr_watch.rs |
| EXE-6 | Seam 1 fakes every program. The fixture's `bin` directory is the whole PATH of the daemon and of every verb it runs, so a missing fake fails as `not found on PATH` and never reaches the real program. Each fake (`gh`, `tailscale`, `systemctl`, `ssh`, `t3`) is a two-line `#!/bin/sh` wrapper the fixture writes, `exec <absolute bun> test/fakes/fake.ts <name> "$@"`. It answers by argv from the fixture's script for that name, can fail with a given stderr line or hang past a timeout, and appends each argv as one JSON line to its log, which tests assert. It is ported from matt-board's `test/fixture/bin/gh`. | none | review | test/fakes/fake.ts |
| CUT-1 | The Cutover's steps are one ordered list, `CUTOVER_STEPS` in `crates/cli/src/verbs/cutover.rs`, in the spec's order. Each step is `{ id, summary, kind }`: a code step has `done(&Io)` and `run(&mut Io)`, and an agent-work step is listed and never run. `agent-flow cutover` prints one line per step, `done\|to do\|agent work <id> <summary>`, after the live matt-board efforts (step 1, which writes nothing and gates nothing). A new step is added there and nowhere else. | none | review | crates/cli/src/verbs/cutover.rs |
| CUT-2 | `agent-flow cutover <step>` runs one code step. It refuses with one line while an earlier code step is not done (`agent-flow cutover: <step>: <earlier id> is not done`). It prints `done <step>` and changes nothing when the step's `done` already holds, and otherwise runs it and prints `ran <step>`. A failure is `agent-flow cutover: <step>: <reason>` (VRB-12), exit 1. It never reads stdin and has no `--yes`: consent is the caller's, and main runs a hard step only after you answer that step's Consent ask. | none | review | crates/cli/src/verbs/cutover.rs |
| CUT-3 | `crates/cli/tests/seam1/cutover.rs` runs every code step against the fixture home with the fakes (EXE-6), asserting each step's lines, the argv each fake logged, a rerun's `done` lines, the order refusal, and a failing fake's one line and exit 1. | none | review | crates/cli/tests/seam1/cutover.rs |
| SCR-1 | A script is one file, `scripts/<name>.ts`, run as `bun scripts/<name>.ts` or its `package.json` alias. It exports `main(argv: string[], io: Io): Promise<number>`, and its last line is `if (import.meta.main) await runMain("<name>", main);`. Nothing else in it calls `process.exit`, reads `process.argv` or `process.env`, or writes to `console`: it reaches the world only through `io` (`io.env`, `io.cwd`, `io.out`, `io.err`). Its top comment states its usage, what it reads and writes, and the rules and ADRs it serves. | none | review | scripts/ledger-count.ts |
| SCR-2 | Exit 0 is a pass, 1 a failure or refusal, 2 a usage error. A failure is exactly one stderr line, `<name>: <reason>` (REL-1's `release: <step id>: <reason>` has this shape). Success prints one short line or the output asked for (LEDGER-COUNT's integer, conformance's `<rule ID> <path>: <text>` lines). `runMain` catches an unexpected throw and prints `<name>: internal error: <message>`, exit 1. | none | review | scripts/lib/io.ts |
| SCR-3 | Shared code lives only in `scripts/lib/`: `io.ts` (`Io`, `runMain`, the captured `testIo`), `exec.ts` and `files.ts` (the SCOPE walk, repo-relative paths). A script imports nothing from `web/` or from another script's file. | none | review | scripts/lib/files.ts |
| SCR-4 | `run({ program, args, timeoutMs, cwd, stdin, inherit })` in `scripts/lib/exec.ts` is the only way a script runs a program: `Bun.spawn` with an argv array, no shell, no `Bun.$`, killed at its timeout. It returns `{ ok: true, stdout }` or `{ ok: false, line }`, with EXE-2's line shape (stderr's first line, never stdout). The sweep streams its steps through `inherit`. | none | C7 | scripts/lib/exec.ts |
| SCR-5 | A script is tested by `scripts/<name>.test.ts` (bun:test), which calls `main` in-process with `testIo()` (captured lines, a given env and cwd) over a temp dir, and asserts the code and the lines. No test reaches the network. A program the script runs is faked on PATH with EXE-6's fake. The sweep's test passes fake steps, proving the order and the stop at the first failure without running cargo. | none | review | scripts/ledger-count.test.ts |
| SCR-6 | A conformance check is one entry in `CHECKS` in `scripts/conformance.ts`: `{ id: "C<n>", rule, root, files, except, find }`, where `find(path, text)` returns the offending lines. A ban is written with `ban(patterns)`; only a check that is not a ban (C3) writes its own `find`. Adding a check takes one commit: the entry, an empty `docs/agents/ledgers/C<n>.txt`, a good and a bad sample under `scripts/fixtures/conformance/C<n>/` that `conformance.test.ts` runs, the row's Check cell, and its line under "How the checks run". A ledger line silences exactly one offence. | none | review | scripts/conformance.ts |

How the checks run gains:
- **C7 (EXE-1, SCR-4).** No `std::process`, `tokio::process` or `Command::new` in `crates/**/*.rs` outside `crates/exec/**` and `crates/*/tests/**`. No `child_process`, `Bun.spawn`, `Bun.spawnSync` or `Bun.$` in `scripts/**` outside `scripts/lib/exec.ts`. Its ledger, `docs/agents/ledgers/C7.txt`, starts empty.
- SCOPE's `scripts/*.ts` becomes `scripts/**/*.ts`, so `scripts/lib/` is checked.

## Considered options

- **Six crates, with a runner copy in each of `daemon`, `t3` and `cli`.** Rejected: three copies drift apart, and a runner in `daemon` alone could not serve `t3` without moving the token out of it, against RCH-5.
- **A failed PR check shown nowhere,** as in matt-board. Rejected: a logged-out `gh` would leave an effort at `pr open` forever, and nothing would say why.
- **One interactive `cutover` run in Bernardo's terminal.** Rejected: it needs him at a terminal on the box for the whole sitting, it fits badly with the agent-work steps in between, and the spec already routes consent through Consent asks.
- **Review only for process calls.** Rejected: one `sh -c` turns an argument into a shell command, and a text ban is as cheap as C2.
- **The spec's create-then-dispatch for `start`.** Rejected: it leaves a moment where the thread exists with nothing in it, and it needs a "one dispatch only" rule that the one-call create makes structural.
- **Leaving each script's structure free.** Rejected: lanes will add scripts, and one `CHECKS` list is where ADR 0015's retro adds a check.
- **A Rust fake binary for Seam 1.** Not chosen: a binary in the `cli` package would ship in the Release. The Bun fake ports matt-board's proven stub, and the box and CI already have Bun.

## Consequences

- **ADR 0038 is amended.**
  - The workspace has seven crates (RS-16).
  - RCH-1 gives way to RCH-8 and RCH-9.
  - The contract gains the areas EXE, CUT and SCR, and the check C7 with its ledger.
  - SCOPE covers `scripts/**/*.ts`.
  - `scripts/conformance.test.ts` tests C7 on one good and one bad sample.
- **For main: the spec.**
  - Its "no rule yet" mentions for the process adapters, the `cutover` verb, the T3 token's issuing call and the scripts now name these rows.
  - Its RS-1 citations read RS-16, and its RCH-1 citations read RCH-8.
  - `t3` joins the fakes on Seam 1's PATH.
  - The effort's PR gains `checkFailed`.
  - The T3 wire script's RPC list gains `orchestration.launchThread`, `orchestration.getThreadProjection` and `projects.mutate`.
- **The retired row VRB-10** ("Superseded by RS-1.") is left as it was: a retired row records its own history.
- No new term in CONTEXT.md.
