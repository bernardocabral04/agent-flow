---
status: accepted
ticket: decision:19 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 4; 3.2 to 3.8 taken on the room's recommendation by Wrap up in Send 3; Resolution accepted in Send 4)
date: 2026-12-11
amends: 0015 (Example `none` with a Planned column, filled at each Integration), 0027 (a Harness file's capabilities are proven by a Harness verification, `agent-flow harness verify`)
supersedes: 0018 (loopback reads: the class retires with `board-block`, ADR 0035)
---

# agent-flow's pattern contract: six Rust crates, one-line refusals, types generated for the page and from T3, a conformance command from day one

ADR 0034 makes the daemon and the command one Rust binary. It is a rewrite of matt-board's TypeScript, and the Board's page stays TypeScript with types generated from the Rust. The new repo `bernardocabral04/agent-flow` (ADR 0029) starts with no code and no `docs/agents/patterns.md`. Without a contract, its first lanes would copy whatever shape they met first, which is the drift ADR 0015 exists to stop. This ADR settles the contract the Foundation lands. Its full text is the appendix below.

Facts read for this room on 2026-12-11:
- **Idle RSS** of tokio 1.54 + axum 0.8 + tokio-tungstenite 0.30 + notify 9 (release build, measured on the box): 4.6 MB on `current_thread`, 5.1 MB on `multi_thread`.
- **Generators.** ts-rs 12.0.1 is stable. specta 2 is still a release candidate. typeshare rejects `flatten` and `untagged`. schemars is at 1.2.3. typify 0.11 does not fully support JSON Schema draft 2020-12.
- **T3's RPC.** It is defined in Effect v4 `Schema` and `effect/rpc` (`packages/contracts/src/rpc.ts`, `orchestrationV2.ts`; tag `v0.1.15` = `4a68c84`). `Schema.toJsonSchemaDocument` emits best-effort draft 2020-12. Its session is issued over HTTP (`/api/auth/session`).
- **One-line clap errors.** clap 4.6 gives `Error::kind()` and the error's context, so a parse error can be printed as one line.

## The decision

- **One Cargo workspace of six crates:** `schema` ← `compiler` ← `store` ← `daemon` ← `cli`, plus `t3`, which depends only on `schema` and is used only by `daemon`.
  - `compiler` is pure: fold, model, diagnoses.
  - `store` owns the instance, the journal's IO, the upgraders (matt-board's journals are read as Legacy efforts), the watcher and `live_model`.
  - `cli` is the `agent-flow` binary.
- **Runtime.** Only `agent-flow daemon` runs tokio, and it runs `current_thread`. Verbs are synchronous and reach the daemon over its Unix socket. The daemon never polls and is lazy (ADR 0034).
- **The 30 MB budget is also a Seam 1 test.** It runs the daemon over a fixture with a fake T3, alongside the Release's own measurement.
- **Errors keep matt-board's contract.**
  - A failure is one stderr line, `agent-flow <verb>: <reason>`, and the exit is 0/1/2, with result codes (ADR 0017).
  - Libraries use `thiserror`, and each refusal has a kind that the API maps to a status once.
  - Workspace lints forbid `unwrap`, `expect`, `panic!`, prints and `exit` outside `cli`'s `io.rs` and tests.
  - A panic hook prints one line.
- **Arguments are parsed by clap derive.** `agent-flow docs` is built from the clap tree, and a Record's fields are documented through `schemars` (`JsonSchema`), so each field's `///` is its only description. Each example passes the parser before it is printed.
- **Types for the page come from ts-rs**, exported by `cargo test`, which also writes `routes.ts` from the schema's `ROUTES` table and `words.ts` from the word maps.
  - The page checks `protocol` once per Environment and then trusts typed bodies. matt-board's runtime check of every response retires.
  - A node's state word is computed by the daemon and served.
  - On a protocol bump, N−1's types are frozen beside N's, with one adapter.
- **T3's wire types are generated from T3's own schemas:** Effect `Schema` → JSON Schema → typify, by `scripts/t3-wire.ts`. Both outputs are committed, and the generated types ignore unknown fields.
  - A Foundation spike proves the pipeline first.
  - Where typify falls short, a post-pass fixes the JSON Schema; the Rust is never edited by hand. quicktype is the fallback.
- **Tests.**
  - Seam 1 runs the built binary as a black box (`assert_cmd`), with the daemon as a process and T3 as a fake WebSocket server replaying recorded frames. matt-board's Seam 1 cases are ported one by one.
  - Unit tests cover only pure functions.
  - Seam 2 is Playwright, in both themes.
- **Every route is one `ROUTES` entry.** The gate (ADR 0005), the device session (ADR 0034) and the Origin and CORS checks are applied once, to the whole router.
  - Nothing skips the gate. The loopback-read class of ADR 0018 retires, because its only reader, `board-block`, retires (ADR 0035).
- **A Harness file's capabilities are proven by a Harness verification,** `agent-flow harness verify <harness>`, run by whoever maintains the plugin and never at init. Its result feeds the missing-capability banner. This avoids "probe", which CONTEXT.md keeps for main's question to a lane.
- **Design.** `web/src/styles/tokens.css` is hand-written from `DESIGN.md`, and a token change edits `DESIGN.md` in the same commit. Every value comes from the tokens. Icons are Lucide only, through one `Icon` component. The page stays React 19 + Vite.
- **Rule IDs.** matt-board's IDs stay wherever the meaning carries into Rust, so ADRs 0017 and 0020 keep citing true rows.
  - Rows with no meaning in Rust are `retired`: VRB-10 (superseded by RS-1) and LOC-1 to LOC-10 (superseded by API-2).
  - New areas: RS, API, RCH, HRN, DRL, GEN, VW and DS.
- **A conformance command from day one:** `bun scripts/conformance.ts <root>` runs four text checks on files only, each with an empty ledger. They are bans that fix no shape:

  | Check | Rule | It bans |
  |---|---|---|
  | C1 | DS-1 | colour literals outside `tokens.css` |
  | C2 | RS-4 | prints and `exit` outside `io.rs` |
  | C3 | VRB-16 | a verb with no `EXAMPLE` or no registration |
  | C4 | VW-6 | `fetch`, `EventSource` or `WebSocket` outside `web/src/api/` |

  - Every shape rule stays `review`.
  - `cargo clippy` cannot be the CONFORMANCE command, by ADR 0015's own definition: it lints the whole repo and writes `target/`. It runs in the sweep instead.
  - REVIEWER is `none`, because ADR 0036's Reviewer covers the Integration verdict.
  - The ledger hard stop (ADR 0036) is live from the first day.
- **The FULL sweep is one script,** `scripts/sweep.ts`: fmt, clippy `-D warnings`, nextest `-j 2`, the generated-types drift check, tsc and biome, the script tests, conformance and LEDGER-COUNT, then Seam 2.
  - The Integration runs it as `heavy -q -- bun scripts/sweep.ts`.
  - GitHub Actions runs the same script on every PR, and the page deploys only after it passes on `main`. (Amended by ADR 0034, 2026-12-23: the box runs it before every merge and before each publish of the page; GitHub's workflow is started by hand.)
- **Example cells.** A row whose exemplar is not written yet reads Example `none`, with the path to write in an added **Planned** column (ADR 0015 allows columns after Check). Each stage's Integration switches every `none` whose Planned path now exists. This holds for any repo the flow builds.
- **The skills' pattern text.** `init` (its `references/patterns.md`), `build`, `lane` and `review` carry ADR 0015's flows unchanged in substance, for any repo. The differences are ADR 0036's Board hard stop for the ledger, the Planned step at Integration, and the ranking line in the Reviewer's prompt.

## Considered options

- **One crate, or a core and a bin.** Rejected: only Cargo can enforce that a verb never imports axum and the compiler never does IO.
- **A `multi_thread` runtime, or everything async.** Rejected: the daemon is all IO, and verbs live for milliseconds.
- **`anyhow` everywhere.** Rejected: its chains print on several lines and lose the refusal's kind.
- **Porting matt-board's `VerbGrammar`.** Rejected for clap: one declaration parses, validates and gives the usage.
- **schemars with runtime validation in the page, or specta 2 with zod.** Rejected: the serializer is the type, version skew is the protocol's job, and specta 2 is still an RC.
- **A hand-written tolerant reader for T3, or strict types.** Recommended by the room (tolerant). Bernardo chose generating from T3's code, which ties the wire to its source and leaves nothing to keep in sync by hand.
- **Unit tests behind a T3 trait.** Rejected: matt-board's black-box cases would not port, and the real client would go untested.
- **New rule IDs.** Rejected: the ADRs that move with the repo cite the old ones.
- **A doc-only contract.** Rejected: an empty ledger makes a check free, and a ban fixes no shape early.
- **A tokens.json generator.** Rejected: one source, and Mermaid reads CSS variables at runtime.
- **Routes declared on the router, with client paths written by hand.** Rejected: paths are never hand-built today.
- **Lanes editing their own Example cell.** Rejected: one file shared by parallel lanes.
- **Keeping loopback reads as a dormant class.** Rejected: a path around the gate with no reader is surface with no use.

## Consequences

- **The Foundation's first two tickets.**
  - The Contract change: the appendix as `docs/agents/patterns.md`, `scripts/conformance.ts` and its tests, `scripts/ledger-count.ts`, the four empty ledgers, and `scripts/sweep.ts`.
  - The T3 wire spike (`scripts/t3-wire.ts`).
- **Charting's Map Notes:** `PATTERNS: present`, `LEDGER: 0 → <n>` (the command form). Each build ticket in scope follows its area's IDs.
- **ADR 0015 is amended:** Example `none` plus a Planned column, filled by each Integration.
- **ADR 0018 is superseded.** No route skips the gate.
- **ADR 0027 is amended.** A Harness file's capability table has `| ID | Capability | Required | Verification step |` with `CAP-<n>` IDs and a `verified:` line, proven by `agent-flow harness verify`.
- **The page loses matt-board's runtime schema check** (old CHIP-3). GEN-4 replaces it.
- **For the build:** over T3's WebSocket, the shell's field is `pendingRuntimeRequest`. The `pendingRequestCount` of ADR 0033 exists only in T3's MCP thread type.
- **ADR 0034's "probes the build carries"** are one-off checks of the build and keep that name.
- **Terms in CONTEXT.md:**
  - new: **Harness verification**;
  - reworded: **Harness unverified**.

## Appendix: the contract the Foundation lands

agent-flow's pattern contract (ADR 0015 formats; decided in room 19, decision:19). The fields, then the recipe. The Foundation lands this file as `docs/agents/patterns.md` in `bernardocabral04/agent-flow`.

RECIPE: docs/agents/patterns.md
SCOPE: crates/**/*.rs, web/src/**/*.ts, web/src/**/*.tsx, web/src/**/*.css, harness/*.md, scripts/*.ts
REFERENCE: none
CONFORMANCE: bun scripts/conformance.ts
LEDGER: docs/agents/ledgers
LEDGER-COUNT: bun scripts/ledger-count.ts
REVIEWER: none

### How the checks run

- `bun scripts/conformance.ts <root>` takes one SCOPE root (`crates`, `web/src`, `harness`, `scripts`). It runs every check whose paths fall under that root. A root that does not exist yet passes. It reads files only: no cargo, no network, no writes. Exit 0 is a pass. Otherwise stdout holds one failing rule ID at the start of each line, followed by the offender.
- Checks C1 to C4, each with one ledger, `docs/agents/ledgers/C<n>.txt`. Every ledger starts empty. An entry is one line, `<repo-relative path>: <the offending text, trimmed>`. There are no line numbers, because they drift.
  - **C1 (DS-1).** No colour literal (`#rgb[a]`, `#rrggbb[aa]`, `rgb(`, `rgba(`, `hsl(`, `hsla(`, `oklch(`) in `web/src/**` outside `web/src/styles/tokens.css`.
  - **C2 (RS-4).** No `println!`, `eprintln!`, `print!`, `eprint!`, `dbg!` or `process::exit` in `crates/**/*.rs` outside `crates/cli/src/io.rs`, `crates/*/tests/**`, `#[cfg(test)]` modules and generated files.
  - **C3 (VRB-16).** Every `crates/cli/src/verbs/<verb>.rs` declares `pub const EXAMPLE`. It is also named as `verbs::<verb>` in `crates/cli/src/main.rs`.
  - **C4 (VW-6).** No `fetch(`, `new EventSource(` or `new WebSocket(`, and no import of `generated/routes`, in `web/src/**` outside `web/src/api/**`.
- `bun scripts/ledger-count.ts` prints one integer: the non-blank lines across `docs/agents/ledgers/*.txt`.
- `scripts/conformance.test.ts` tests each check on one good and one bad sample.
- The FULL sweep is `scripts/sweep.ts` (RS-14). It runs the conformance command on every root, then LEDGER-COUNT.
- **Example cells.** A row whose exemplar is not written yet reads `none` in Example, with the path to write in the added **Planned** column. Each stage's Integration switches every `none` whose Planned path now exists to that path, in the Integration commit (decision 3.2).

### Recipe

| ID | Rule | Example | Check | Planned |
|---|---|---|---|---|
| RS-1 | The workspace has six crates under `crates/`: `schema`, `compiler`, `store`, `t3`, `daemon` and `cli` (the `agent-flow` binary). A crate depends only on crates before it in schema ← compiler ← store ← daemon ← cli. `t3` depends only on `schema` and is used only by `daemon`. `compiler` does no IO: no `std::fs`, `std::net`, `std::process` or tokio. | none | review | Cargo.toml, crates/compiler/Cargo.toml |
| RS-2 | Every dependency's version sits once in `[workspace.dependencies]`, and a crate takes it with `<dep>.workspace = true`. A new dependency of the daemon keeps RS-9 green. | none | review | Cargo.toml |
| RS-3 | `[workspace.lints]` sets `unsafe_code = "forbid"` and denies the clippy lints `unwrap_used`, `expect_used`, `panic`, `print_stdout`, `print_stderr`, `exit`, `dbg_macro`, `todo` and `unimplemented`. Every crate sets `[lints] workspace = true`. An `allow` is permitted only in tests, in `crates/cli/src/io.rs` and on generated modules, always with a `reason`. The sweep runs `cargo clippy --workspace --all-targets -- -D warnings`. | none | review | Cargo.toml |
| RS-4 | Outside `crates/cli/src/io.rs`, tests and generated code there is no `println!`, `eprintln!`, `print!`, `eprint!`, `dbg!` or `process::exit`. A verb prints through `Io` (VRB-3), and the daemon logs through `tracing` (RS-11). | none | C2 | crates/cli/src/io.rs |
| RS-5 | A library crate's errors are `thiserror` enums, one per seam (`WriteRefused`, `CompileError`, `InstanceConfigError`, `T3Error`), and each variant displays as one line. A refusal that can reach the API has a `RefusalKind` (a schema vocabulary) through `fn kind(&self)`. There is no `anyhow`, and no `Box<dyn Error>` in a pub signature. | none | review | crates/store/src/journal_write.rs |
| RS-6 | `main` installs one panic hook, `install_panic_hook` in `crates/cli/src/refusal.rs`. It prints `agent-flow <verb>: internal error: <message>` on one line and exits 1, or 2 for a verb with a result code. The release profile keeps `panic = "unwind"`. The daemon runs each request and each event handler as a task, and a panic there is logged and ends only that task. | none | review | crates/cli/src/refusal.rs |
| RS-7 | Only `agent_flow_daemon::run` builds a runtime, and it is tokio `current_thread`. Nothing else starts a runtime or spawns an OS thread, except the `notify` watcher's own thread and the drill's scoped lane reads (`crates/cli/src/verbs/drill.rs`). Verbs are synchronous, and a verb reaches the daemon only through the blocking Unix-socket client `crates/cli/src/daemon_client.rs`. | none | review | crates/daemon/src/lib.rs |
| RS-8 | The daemon acts only on a T3 push, a file-system event or a request. A timer exists only for a named deadline (a ring, Drill late, a session expiry, a reconnect backoff), declared as a named `const` `Duration` in the module that owns it. An effort's model is compiled only while a browser subscribes to it or an alarm rule needs it, and is dropped when the last subscriber leaves. A Settled or Legacy effort is read only when it is opened. | none | review | crates/daemon/src/events.rs |
| RS-9 | The Seam 1 test `budget` starts the daemon over the fixture (10 efforts, one Legacy effort and the fake T3) and waits for it to come to rest. It fails above 30 MB of `VmRSS`, or above 1 % CPU over 10 s. | none | review | crates/cli/tests/seam1/budget.rs |
| RS-10 | Every path, socket and port comes from one `Instance` (`crates/store/src/instance.rs`), built from the XDG defaults of ADR 0034 or from a test instance's environment. No code joins a path under the state or config directory itself. | none | review | crates/store/src/instance.rs |
| RS-11 | The daemon logs only through `tracing`: one line per event to stderr (journald or launchd), at the level in `AGENT_FLOW_LOG` (default `info`). No log line holds a secret, a Card answer, a Pairing code, a device key or a Record body. Verbs never log. | none | review | crates/daemon/src/lib.rs |
| RS-12 | Seam 1 is one test target, `crates/cli/tests/seam1/main.rs`, with one module per area. It runs the built binary with `assert_cmd` against a fixture instance in a temp dir (`fixture.rs`). The daemon runs as a child process, and T3 is `fake_t3.rs` replaying recorded frames. A ported case names its matt-board origin in a comment (`// from test/seam1/15-eta.test.ts`). It runs as `cargo nextest run -j 2`. | none | review | crates/cli/tests/seam1/main.rs |
| RS-13 | Unit tests cover only the pure functions of `crates/schema` and `crates/compiler`, as table tests in the module's `#[cfg(test)] mod tests`. No unit test reaches IO, and none mocks a trait. | none | review | crates/compiler/src/fold_status.rs |
| RS-14 | `scripts/sweep.ts` is the one list of the FULL sweep's steps. They run in order and stop at the first failure, naming it: (1) `cargo fmt --check`; (2) clippy (RS-3); (3) `cargo nextest run --workspace -j 2`; (4) `git diff --exit-code web/src/generated`; (5) the page's `tsc` and `biome check web scripts`; (6) `bun test scripts/`; (7) conformance on every SCOPE root, then LEDGER-COUNT; (8) Seam 2 with `--workers=2`. The Integration runs it as `heavy -q -- bun scripts/sweep.ts`, and GitHub Actions runs it on every PR. The page deploys only after it passes on `main`. A new step is added there and nowhere else. | none | review | scripts/sweep.ts |
| VRB-1 | A verb is one file, `crates/cli/src/verbs/<verb>.rs`, exporting `Args` (clap `#[derive(Args)]`) and `pub fn run(args: Args, io: &mut Io) -> Exit`. It is a variant of `Verb` (`#[derive(Subcommand)]`) in `crates/cli/src/main.rs`, whose doc comment is its one-line summary. | none | review | crates/cli/src/verbs/eta.rs |
| VRB-2 | A failure prints exactly one stderr line, `agent-flow <verb>: <reason>`, and exits 1 (refused or failed) or 2 (usage error). Success exits 0 and prints one short line, or the text the verb was asked for. A verb with a result code takes its codes from VRB-14 instead. | none | review | crates/cli/src/verbs/eta.rs |
| VRB-3 | A verb reaches the world only through `Io` (`io.env`, `io.cwd`, `io.instance()`, `io.stdin()`, `io.out`, `io.err`), never through `std::env`, `std::io::stdout` or `std::process`. It calls `io.instance()` only after its arguments parse, so a usage error needs no instance. | none | review | crates/cli/src/verbs/eta.rs |
| VRB-4 | Arguments are parsed only by the clap derive on the verb's `Args`. A value with a shape is typed as a schema newtype whose `FromStr` validates it (`TicketId`, `AbsPath`, `Line`), and no verb checks its arguments by hand. A clap error becomes one line through `usage_line(&err)` in `crates/cli/src/refusal.rs`, built from `kind()` and the error's context, and exits 2. | none | review | crates/cli/src/refusal.rs, crates/cli/src/verbs/eta.rs |
| VRB-5 | A verb matches only the refusal variants it expects (`WriteRefused`, `CompileError`, or `DrillBoundPassed` for a verb with a time bound) and prints their line as the failure. Anything else goes up with `?` to `main`, which prints one line and exits 1, or 2 for `InstanceConfigError` and for a verb with a result code (VRB-14). | none | review | crates/cli/src/verbs/eta.rs, crates/cli/src/verbs/drill.rs |
| VRB-6 | A verb that reads the live model writes nothing and takes the T3 facts from the daemon through `daemon_client::ask_facts`. With no answer within the Board answer wait (one second), it compiles with no facts, so a daemon that is down never reads as a main that is down. Only the drill passes its instance's wait, which only a test instance lengthens (`AGENT_FLOW_TEST_ANSWER_WAIT`), and its no-answer WARN names the wait it had. | none | review | crates/cli/src/verbs/show.rs |
| VRB-7 | A verb that writes a Record writes only through `append_status_write` or `append_room_write` in `crates/store/src/journal_write.rs`. It never writes a journal file itself, and a refused write leaves the journal unchanged. | none | review | crates/cli/src/verbs/status.rs |
| VRB-8 | The file opens with a `//!` module doc whose first line is the usage, `agent-flow <verb> <args>`. The doc then says what the verb prints, reads and writes, and names the ADRs. | none | review | crates/cli/src/verbs/status.rs |
| VRB-9 | The verb gets a `### <verb>` section in `agent-flow docs`, built by `crates/cli/src/docs.rs` from the clap tree of `Verb`. The verb's `EXAMPLE` passes `try_parse_from` before it is printed. Record and op fields print from their `JsonSchema` (OP-1). The scoped view that uses the verb includes the section. | none | review | crates/cli/src/docs.rs |
| VRB-10 | Superseded by RS-1. | none | retired | |
| VRB-11 | A verb is tested in Seam 1 through the built binary, `fixture.command([...])`, asserting the exit code, the stdout lines and the stderr lines. Its name joins the `VERBS` list in `crates/cli/tests/seam1/skeleton.rs`. | none | review | crates/cli/tests/seam1/eta.rs |
| VRB-12 | A verb fails only through `fail = failer(io, "<verb>")` from `crates/cli/src/refusal.rs`, which prints the one line of VRB-2 and returns the code (1 unless given). No verb writes a failure to `io.err` itself. `main`'s catch-all and the panic hook print through the same helper. | none | review | crates/cli/src/refusal.rs |
| VRB-13 | A verb that reads the live model gets it from `live_model(&instance, effort, facts)` in `crates/store/src/live.rs`, which returns the `EffortModel` or a named refusal (its kind and one line). No verb reads or compiles an effort itself, and a projection such as `live_snapshot` is built over `live_model`. | none | review | crates/cli/src/verbs/eta.rs |
| VRB-14 | A read-only verb may carry a result code, declared by `result_code: true` in its `VERB_TRAITS` entry: 0 means it ran and found nothing to act on, 1 that it printed something to act on, 2 that it could not answer in full. Every `fail` of such a verb returns 2, and `main` exits 2 on its uncaught error or panic. | none | review | crates/cli/src/verbs/drill.rs |
| VRB-15 | Every subcommand of `Verb` has a docs section. The drift guard `crates/cli/tests/seam1/docs.rs` walks `Verb::command().get_subcommands()` and fails a verb with no section; `status` and `room` keep their own tables (`StatusVerb`, `RoomVerb`). | none | review | crates/cli/tests/seam1/docs.rs |
| VRB-16 | Every file in `crates/cli/src/verbs/` declares `pub const EXAMPLE` and is named as `verbs::<verb>` in `crates/cli/src/main.rs`. | none | C3 | crates/cli/src/verbs/eta.rs |
| OP-1 | An op is a struct `<Verb>Op` in `crates/schema/src/status_record.rs` with `#[serde(deny_unknown_fields)]`, deriving `Serialize`, `Deserialize` and `JsonSchema`, and with a `///` on every field, which the docs print. It is a variant of `StatusOp` (`#[serde(tag = "verb", rename_all = "kebab-case")]`), and of `StatusRequestOp` when an agent types it. | none | review | crates/schema/src/status_record.rs |
| OP-2 | Field types come from `crates/schema/src/vocab.rs`: the newtypes `Line`, `AbsPath`, `TicketId` and `AgentName`, which validate in `TryFrom<String>` under `#[serde(try_from = "String")]`, and the enums. A new fixed vocabulary is one enum with `rename_all = "kebab-case"` and `strum::VariantArray`, and `docs::vocabularies()` prints it. | none | review | crates/schema/src/vocab.rs |
| OP-3 | A rule one op can check alone is its `fn check(&self) -> Result<(), WriteRefused>`. A rule that needs the folded Record sits in `apply_status_write`, and one that spans Records in `crates/compiler/src/ownership.rs`. | none | review | crates/schema/src/status_record.rs |
| OP-4 | Who may write the op is one entry in `STATUS_WRITERS`. A room never writes a Status Record. | none | review | crates/schema/src/status_record.rs |
| OP-5 | The command line is one variant of `StatusVerb` (clap), placed where the docs should print it. Its `Args` become the op through `From<Args> for <Verb>Op`, which is a plain field copy unless flags must be combined into one field. | none | review | crates/cli/src/verbs/status.rs |
| OP-6 | The op gets one arm in `apply_status_write` (`crates/compiler/src/fold_status.rs`), whose match has no `_` arm. The arm returns the one-line reason, or changes `FoldedStatus`, whose new field starts in `FoldedStatus::empty()`. The same fold checks a write before `store` appends it, and replays the journal on read. | none | review | crates/compiler/src/fold_status.rs |
| OP-7 | An op never carries a time or a version: no op type has such a field. `store::journal_write` stamps `v` and `at` on the envelope. | none | review | crates/schema/src/journal.rs |
| OP-8 | A new op or a new optional field stays within `CURRENT_VERSION`. A breaking change ships a pure upgrader in `UPGRADERS` (`crates/schema/src/version.rs`). Journal files are never rewritten, and a retired field is dropped on read. matt-board's journals read as Legacy efforts through the same upgraders. | none | review | crates/schema/src/version.rs |
| OP-9 | The op gets one `STATUS_EXAMPLES` entry in `crates/cli/src/docs.rs`, with its values taken from the vocabularies where one exists. The docs parse the example as a command line and validate it as a `StatusWrite` before printing, and they never restate the schema by hand. | none | review | crates/cli/src/docs.rs |
| OP-10 | A successful write prints one short line, built by `confirmation(&op)` in `crates/cli/src/verbs/status.rs`: by default `recorded <the verb's words as typed>`. An op gets its own arm only when its line carries a value of the op (a ticket, a name, a count). | none | review | crates/cli/src/verbs/status.rs |
| OP-11 | The op's words join `SPEC_STATUS_VERBS` in `crates/cli/tests/seam1/docs.rs`, which must equal the subcommands of `StatusVerb`. Its behaviour is tested in Seam 1 through the binary, asserting the output, the API responses and the journal bytes. | none | review | crates/cli/tests/seam1/status_record.rs |
| LOC-1 | Superseded by API-2. | none | retired | |
| LOC-2 | Superseded by API-2. | none | retired | |
| LOC-3 | Superseded by API-2. | none | retired | |
| LOC-4 | Superseded by API-2. | none | retired | |
| LOC-5 | Superseded by API-2. | none | retired | |
| LOC-6 | Superseded by API-2. | none | retired | |
| LOC-7 | Superseded by API-2. | none | retired | |
| LOC-8 | Superseded by API-2. | none | retired | |
| LOC-9 | Superseded by API-2. | none | retired | |
| LOC-10 | Superseded by API-2. | none | retired | |
| API-1 | Every route is one entry in `ROUTES` (`crates/schema/src/routes.rs`): its id, method, path pattern, request and response types, and kind (read, write or events). The router is built from `ROUTES` in `crates/daemon/src/api/mod.rs`, with one handler per id in `crates/daemon/src/api/<id>.rs`. No route is added to the router by hand. | none | review | crates/schema/src/routes.rs, crates/daemon/src/api/mod.rs |
| API-2 | The gate (ADR 0005: through `tailscale serve`, Bernardo's login, a whois naming an Allowed device) and the device session (ADR 0034: a request signed by the paired device key) are two layers, applied once to the whole router in `api/mod.rs`. No handler checks either itself. Only the pairing routes skip the device session, by a flag in their `ROUTES` entry. Nothing skips the gate: there is no loopback read, because ADR 0018's class retired with `board-block` (ADR 0035). | none | review | crates/daemon/src/api/mod.rs |
| API-3 | A write is a JSON POST with `Origin` exactly `https://agent-flow.basalticware.com` (or a test instance's dev origin), `Content-Type: application/json`, and ids only in its body (ADR 0005). CORS answers only that origin. Both are checked once in `api/mod.rs`. | none | review | crates/daemon/src/api/mod.rs |
| API-4 | A handler holds no logic. It takes the typed request, calls one function of `store`, `compiler` or the daemon's send pipeline (the same function a verb calls when the action has a verb), and returns the typed response. | none | review | crates/daemon/src/api/send.rs |
| API-5 | A refusal is `ErrorResponse { error, code }`: a one-line `error` and an `ErrorCode`. The HTTP status is chosen once, from the refusal's `RefusalKind`, in `api/error.rs`. A success carries `cache-control: no-store`. | none | review | crates/daemon/src/api/error.rs |
| API-6 | Live events are one SSE stream per page and Environment at the `events` route, authorised by a short-lived ticket from the `events-ticket` route. It sends `ready` first, then one `change` per topic that changed, then heartbeats. The topics are a schema enum. | none | review | crates/daemon/src/api/events.rs |
| API-7 | `PROTOCOL` (`crates/schema/src/protocol.rs`) is served by the `hello` route beside the Release version. It rises only on a breaking change to a `ROUTES` entry or a generated type: a removed or renamed field, a changed meaning, a removed route. An added optional field or route does not raise it. | none | review | crates/schema/src/protocol.rs |
| API-8 | Every route is tested in Seam 1 over raw HTTP to the instance's daemon, signed with the fixture's device key. It asserts the 200 body, 403 without the gate, 401 for an unsigned or expired session, 403 for a wrong Origin, and each refusal's code. | none | review | crates/cli/tests/seam1/api.rs |
| RCH-1 | The T3 reach is `crates/t3`, and its interface is `T3Client` (`crates/t3/src/client.rs`): connect, the shell subscription (threads and their status), a thread subscription, `dispatch(thread, text)` and archive. No other crate names a T3 method or a T3 wire type. | none | review | crates/t3/src/client.rs |
| RCH-2 | `crates/t3/src/wire/generated.rs` is generated by `bun scripts/t3-wire.ts <t3 checkout> <tag>`. The script runs Effect's `Schema.toJsonSchemaDocument` over T3's `packages/contracts` schemas for the RPCs in its list, writes `crates/t3/schema/t3-<version>.json`, and runs typify over it. Both files are committed and never edited by hand, so a build never needs T3's source. The compacted shell options stay off. | none | review | scripts/t3-wire.ts, crates/t3/src/wire/generated.rs |
| RCH-3 | The generated types ignore unknown fields. The T3 version they were generated from is the Harness file's `verified:` line. A T3 upgrade means: regenerate, re-record `crates/t3/fixtures/t3-<version>/`, then run `agent-flow harness verify`. | none | review | crates/t3/fixtures |
| RCH-4 | Every text the daemon dispatches (a Send, an ask answer, a ring) is built by one function, `dispatch_text`, which names its maker (`… · created by agent-flow`) and is checked against the asks log before it is sent (ADR 0030). | none | review | crates/t3/src/dispatch.rs |
| RCH-5 | The daemon's T3 session token lives in `~/.config/agent-flow/` (0600). It is issued and renewed by `crates/t3/src/auth.rs` with no person, and it never leaves the crate: no log line, no API body. | none | review | crates/t3/src/auth.rs |
| RCH-6 | On a dropped socket the client reconnects with a named backoff (RS-8) and resyncs the whole shell. T3 not answering feeds Main down (ADR 0030). | none | review | crates/t3/src/client.rs |
| RCH-7 | The reach is tested only through the fake T3 (`crates/cli/tests/seam1/fake_t3.rs`) replaying recorded frames in Seam 1. There is no unit test of the client. | none | review | crates/cli/tests/seam1/fake_t3.rs |
| HRN-1 | There is one Harness file per harness, `harness/<harness>.md`, with the same sections in the same order: launch, address, report, a message mid-run, resume, worktree, cap, review on another provider (ADR 0036), capabilities (ADR 0027). | none | review | harness/claude-t3.md |
| HRN-2 | The capabilities are one table, `\| ID \| Capability \| Required \| Verification step \|`. IDs are `CAP-<n>`, never renamed or reused. A `verified:` line names the harness and T3 versions the last Harness verification passed on. | none | review | harness/claude-t3.md |
| HRN-3 | `agent-flow harness verify <harness>` runs every verification step of the file's table. It prints `pass\|fail <ID> <evidence>` per capability, writes `harness/<harness>.json` in the state dir (read by the missing-capability banner), archives its T3 threads, and never runs at init. Its result code follows VRB-14: 0 when every required capability passes, 1 when one fails, 2 when it could not run. | none | review | crates/cli/src/verbs/harness.rs |
| HRN-4 | The verb's step table and each file's capability IDs are equal. The Seam 1 module `harness.rs` parses every Harness file and compares them. | none | review | crates/cli/tests/seam1/harness.rs |
| HRN-5 | A skill reads only its harness's file. A difference between harnesses lives in the Harness file, never as a branch in a skill (ADR 0027). | none | review | harness/claude-t3.md |
| DRL-1 | A diagnosis is one variant of `Diagnosis` in `crates/schema/src/vocab.rs`, with one pure rule function in `crates/compiler/src/drill.rs` over `DrillFacts` (the model, the T3 facts and now). | none | review | crates/compiler/src/drill.rs |
| DRL-2 | The rules run in the one precedence table `DIAGNOSIS_ORDER` in `drill.rs`, and a row gets the first diagnosis whose rule holds. The module doc states the order and why. | none | review | crates/compiler/src/drill.rs |
| DRL-3 | A diagnosis that asks main for an action has its line in `action_line(Diagnosis)`, one match with no `_` arm. The drill prints it on the row (ADR 0019). | none | review | crates/compiler/src/drill.rs |
| DRL-4 | A retired diagnosis (`TICK-MISSING`, `TICK-EXPIRING`) still reads in Legacy Records through the upgraders, but no rule emits it. | none | review | crates/schema/src/version.rs |
| DRL-5 | Each rule has table tests in `drill.rs` (RS-13), and the drill is tested in Seam 1 through `agent-flow drill` with the fake T3, asserting its rows and its result code. | none | review | crates/cli/tests/seam1/drill.rs |
| GEN-1 | Every type that crosses the API derives `ts_rs::TS` with `#[ts(export)]` into `web/src/generated/`. The `export_bindings` test in `cargo test` exports them, and also writes `routes.ts` from `ROUTES` and `words.ts` from the word maps (CHIP-10). | none | review | crates/schema/src/routes.rs |
| GEN-2 | `web/src/generated/` is never edited by hand. The sweep fails when `git diff --exit-code web/src/generated` is not clean after the tests. | none | review | scripts/sweep.ts |
| GEN-3 | On a `PROTOCOL` bump, the previous generated directory is frozen as `web/src/generated/protocol-<N−1>/`, and one adapter, `web/src/api/protocol.ts`, maps N−1 responses to N. Both go at the next bump. | none | review | web/src/api/protocol.ts |
| GEN-4 | The page checks `protocol` from `hello` once per Environment connection, and after that trusts typed bodies. It never re-validates a response's shape. | none | review | web/src/api/client.ts |
| VW-1 | A view is one folder `web/src/views/<view>/` holding `<View>.tsx`, routed in `web/src/router.tsx` on `/e/<environment>/<effort>` paths (ADR 0034). | none | review | web/src/views/effort/Effort.tsx |
| VW-2 | A view gets its data only through `useModel(environment, key)` from `web/src/api/useModel.ts`: one cache per Environment, re-fetched on that Environment's event stream. | none | review | web/src/api/useModel.ts |
| VW-3 | Every request goes through the per-Environment client `web/src/api/client.ts`, which builds paths only from `generated/routes.ts` and signs each request with the device key. | none | review | web/src/api/client.ts |
| VW-4 | While its Environment is offline, a view renders that Environment's last known state from the browser with "offline since …", and disables every send. A prepared answer waits in the browser (ADR 0034). | none | review | web/src/views/effort/Effort.tsx |
| VW-5 | Every view has a Seam 2 spec, `test/seam2/<view>.spec.ts`, run against the built page and a dev daemon with fixtures, in both colour schemes. It finds elements by `data-*` attributes. | none | review | test/seam2/effort.spec.ts |
| VW-6 | No file outside `web/src/api/` calls `fetch(`, `new EventSource(` or `new WebSocket(`, or imports `generated/routes`. | none | C4 | web/src/api/client.ts |
| DS-1 | No colour literal (`#hex`, `rgb(`, `rgba(`, `hsl(`, `hsla(`, `oklch(`) appears in `web/src` outside `web/src/styles/tokens.css`. | none | C1 | web/src/styles/tokens.css |
| DS-2 | Sizes, radii, spacing, motion durations and font families in CSS come only from the variables in `tokens.css`. `tokens.css` implements `DESIGN.md`, and a token change edits `DESIGN.md` in the same commit. | none | review | web/src/styles/tokens.css |
| DS-3 | Icons are Lucide only, through `web/src/ui/Icon.tsx` (`<Icon name=…/>`, stroke 1.75). | none | review | web/src/ui/Icon.tsx |
| DS-4 | Geist, Geist Mono and Lucide ship with the page. The page loads nothing from any origin other than its own and each Environment's API. | none | review | web/index.html |
| DS-5 | Every colour token has a dark and a light value, and each text-on-fill pair passes WCAG AA in both themes (DESIGN.md). | none | review | web/src/styles/tokens.css |
| DS-6 | Mermaid colours are read from the CSS variables at render time (`web/src/markdown/diagram.ts`), never hard-coded. | none | review | web/src/markdown/diagram.ts |
| CHIP-1 | A chip is the `Chip` primitive in `web/src/ui/Chip.tsx`: a `span` with the classes `chip` and `chip-<tone>`. It is not clickable; wrap it in a Link or a Button when it must act. | none | review | web/src/ui/Chip.tsx |
| CHIP-2 | A new look is a new `ChipTone` member and one `.chip-<tone>` rule in `web/src/ui/ui.css`. A new hue is a new token in `tokens.css` (DS-1). | none | review | web/src/ui/ui.css |
| CHIP-3 | A ticket chip draws what the model serves and re-derives nothing. Its value is a field of `TicketNode` in `crates/schema/src/model.rs`, compiled by the daemon, and the page only formats it. | none | review | web/src/graph/Node.tsx |
| CHIP-4 | In the graph node a chip sits in `TicketFoot` with `className="node-chip"`, its text inside `<span className="node-chip-text">`, so it gives way with an ellipsis inside the node's fixed size (`--node-w` by `--node-h`). A `title` carries the full text when it can be cut. | none | review | web/src/graph/Node.tsx |
| CHIP-5 | A chip that words an enum keeps its words in a `Readonly<Record<Enum, string>>` map, so a new value fails the typecheck until it has a word. | none | review | web/src/ui/RoomTypeChip.tsx |
| CHIP-6 | A ghost node and a broken node show none of a ticket's ordinary chips: `TicketFoot` returns early for `t.ghost`, and `NodeFoot` for `node.broken`. | none | review | web/src/graph/Node.tsx |
| CHIP-7 | An icon that only decorates is `aria-hidden`. An icon that carries meaning has `role="img"` and an `aria-label` with its word. | none | review | web/src/ui/Icon.tsx |
| CHIP-8 | A ticket chip is tested in Seam 2: the spec finds the node by `data-node="<ticket id>"` and asserts the chip's text. | none | review | test/seam2/graph.spec.ts |
| CHIP-9 | A label with a fill or an outline is a `Chip`, in every view, and no class copies the chip's look. In a graph node only the state word and the node flags are plain text; every chip there takes CHIP-4's `node-chip` shape. | none | review | web/src/graph/Node.tsx |
| CHIP-10 | The words for a model value that more than one view prints, or that the daemon prints too, are written once, in `crates/schema/src/words.rs`, and exported to `web/src/generated/words.ts` (GEN-1). No view, verb or compiler module keeps its own copy. | none | review | crates/schema/src/words.rs |
| CHIP-11 | A node's state word is computed only by `node_state_word` in `crates/schema/src/model.rs` and served on the node as `stateWord`. The page never derives it. | none | review | crates/schema/src/model.rs |
| CHIP-12 | While a ticket's room waits for a Send, every view that shows its state adds "needs you" in words: after the recorded state (`claimed · needs you`), or alone while that is open or none. Waiting is never shown by colour alone. | none | review | web/src/graph/Node.tsx |
| CHIP-13 | The state chip is drawn only by `NodeStateChip`, whose tone has one rule: `error` when broken, `waiting` when the node requires attention or its phase is waiting, `working` when its phase is working, and default otherwise. | none | review | web/src/ui/NodeStateChip.tsx |
| CHIP-14 | A chip that words a model enum is its own component, `web/src/ui/<Name>Chip.tsx`, holding the word map (CHIP-5) or its `words.ts` import, the tone, a `title` with the meaning and `data-<name>="<value>"` on the chip. A fixed mark that two or more views show is one too. | none | review | web/src/ui/RoomTypeChip.tsx |
| CHIP-15 | An inline `<Chip>` is only for free text (a SHA, an ADR title, a name, a composed status line), or for a literal that one view shows. | none | review | web/src/graph/Node.tsx |
| CHIP-16 | A Seam 2 spec finds a component chip by its `data-<name>` attribute inside the node or the row, never by `.chip`, a tone class or its text. It may then assert the text. | none | review | test/seam2/room-types.spec.ts |
| BAN-1 | A banner kind is a variant of `Banner` (`#[serde(tag = "kind")]`) in `crates/schema/src/model.rs`, and the variant carries everything the page draws. | none | review | crates/schema/src/model.rs |
| BAN-2 | The daemon alone decides which banners show and in what order: `banners()` in `crates/compiler/src/banners.rs` pushes them in stacking order, from inputs the compile computed. Its module doc states the order and when each one shows. | none | review | crates/compiler/src/banners.rs |
| BAN-3 | The page only draws: one `case` in `BannerView`'s switch in `web/src/views/effort/Banners.tsx`. The root is `<section className="banner banner-<kind>" data-banner="<kind>" aria-label="<Title>">`, holding `<p className="banner-text">` with the title in `<span className="banner-title">`. | none | review | web/src/views/effort/Banners.tsx |
| BAN-4 | Banner styles live in `web/src/views/effort/effort.css`: `.banner-<kind>` for the tint, from the tokens. A kind on the plain banner background has none. The glyph is an `<Icon>` (DS-3) at the start of the title span, `aria-hidden`. | none | review | web/src/views/effort/effort.css |
| BAN-5 | Every banner has a compact phone text, chosen with `useIsPhone()`, and each of its controls is at least 44 px on the phone. | none | review | web/src/views/effort/Banners.tsx |
| BAN-6 | A banner action runs through `useAction(() => api.<route>(…), offered)` on a `Button size="sm"`, disabled while it runs and until the model stops offering it. A refusal shows its `errorLine` in `<p className="banner-error" role="alert">`. | none | review | web/src/views/effort/Banners.tsx |
| BAN-7 | A new banner kind gets an arm in `banner_text` in `crates/compiler/src/snapshot.rs`, so `agent-flow show` names it. | none | review | crates/compiler/src/snapshot.rs |
| BAN-8 | A banner built from liveness shows in the live view only, never under the scrubber. A banner that holds at the moment compiled may show scrubbed too. | none | review | crates/compiler/src/banners.rs |
| BAN-9 | A banner is tested on both seams. Seam 1 asserts `model.banners`; Seam 2 selects `[data-banner="<kind>"]` and asserts the stacking order from the `data-banner` attributes. | none | review | crates/cli/tests/seam1/liveness.rs, test/seam2/effort-chrome.spec.ts |
| BAN-10 | Each banner kind is its own component, `<Kind>Banner`, in `web/src/views/effort/Banners.tsx`. `BannerView`'s switch only picks it and passes the variant's fields, `model` and `phone`. | none | review | web/src/views/effort/Banners.tsx |
| BAN-11 | A banner's title is followed by ` · ` in the desktop text and in the phone text. A banner text has no dash separator. | none | review | web/src/views/effort/Banners.tsx |
| BAN-12 | A banner's title is written once, in `BANNER_TITLES` in `crates/schema/src/words.rs`, and exported in `words.ts`. The `aria-label`, the title span and `banner_text` all read it. | none | review | crates/schema/src/words.rs |
