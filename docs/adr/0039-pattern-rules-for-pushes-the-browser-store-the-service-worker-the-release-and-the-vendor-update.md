---
status: accepted
ticket: decision:21 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 4; Resolution card R accepted in Send 4)
date: 2026-12-11
amends: 0038 (new areas PSH, BST, SW, REL and VND; conformance checks C5 and C6; RS-14 superseded by RS-15)
---

# Pattern rules for pushes, the browser store, the service worker, the Release and the vendor update

The spec names five modules that no rule of ADR 0038's contract covers: the push senders, the browser store, the service worker and installable page, the Release, and the vendor update script. Without a rule, the first lane to build one invents its shape and the rest copy it. This ADR adds their rows to the contract.

Facts read for this room on 2026-12-11 (research 21a, `.scratch/new-flow-plugin/research/21a-uncovered-modules-facts.md`):
- **Web Push.** The Push API gives one subscription per service worker registration, bound to one VAPID key. The spec allows several scopes on one origin, but no source proves several push-subscribed scopes inside one installed iOS web app. WebKit removes every subscription of the origin after three pushes that show no notification. `notificationclick` often does not fire on iOS (WebKit bug 268797).
- **Rust.** `web-push` 0.11 brings isahc, or hyper 0.14 with OpenSSL. `web-push-native` 0.6 only encrypts, and returns an `http` 1.x request to send with any client. reqwest 0.13 sits on the same hyper 1 as axum.
- **Browser.** A non-extractable `CryptoKey` is structured-cloneable into IndexedDB, as T3's web client does with its P-256 DPoP key. `navigator.storage.persist()` exists from Safari 17. T3 keeps its connection catalog in IndexedDB and ships no service worker.
- **matt-board's prior art.** `server/src/watch/push.ts` (sent, or not sent with one line) and `scripts/install.sh` (idempotent `put_file`, `--prefix`, `--dry-run`, `--rollback`).
- **Matt Pocock's skills.** The clone is at `c55ee46` (MIT). The installed plugin 1.3.1's `domain-modeling` writes `GLOSSARY.md`; `c55ee46` writes `CONTEXT.md`, as agent-flow does.

## The decision

- **Pushes.** One pure function in the compiler, `plan_pushes`, decides what goes to whom and when. It is tested by table tests. The daemon only sends: one module per service, each returning `Sent` or `NotSent(<one line>)`, and never an error. There is no trait; Seam 1 swaps the endpoints through the test instance.
  - All outbound HTTP goes through one `Outbound` client: reqwest with rustls on `ring`, plus `web-push-native` for encryption.
  - Keys sit at 0600 in the config directory.
- **The browser store.** One IndexedDB database, behind `web/src/store/`. The theme alone is in localStorage, read before the first paint.
  - Snapshots carry their protocol. A stale one is dropped, never migrated.
  - Secrets are never stored.
  - A 401 deletes everything of that Environment except a `pair again` row.
- **The service worker.** It shows pushes and opens their links, and does nothing else. It never pushes silently and never fetches or caches.
  - One registration per Environment, at scope `/push/<environment>/`, proven by a build probe on the iPhone.
  - If the probe fails, the fallback is one shared VAPID key pair with one registration.
- **The Release.** One ordered `STEPS` list, idempotent through `putFile`, with paths from one function and `--prefix`/`--dry-run`.
  - A failed self-check (`agent-flow check`, the 30 MB budget) rolls back by itself.
  - `--on mac` runs the Mac's own clone at the same commit.
  - The seeds stay as ADR 0005 has them (room answer 2.1 B).
- **The vendor update.** The script is the only writer. It copies verbatim at an exact commit, refuses a LICENSE that is not MIT, and writes a sha256 lock that the sweep verifies. It never commits.
  - The first pin is `c55ee46`.
- **Two conformance checks join C1 to C4**, each with an empty ledger:
  - **C5 (BST-1):** no `indexedDB`, `localStorage`, `sessionStorage` or `caches` in `web/src/**` outside `web/src/store/`.
  - **C6 (SW-1, SW-2):** no `fetch(`, `caches`, `importScripts(` or `addEventListener("fetch"` in `web/src/sw/**`, and no `navigator.serviceWorker` in `web/src/**` outside `web/src/api/push.ts`.
- **RS-14 is superseded by RS-15**, which adds `bun scripts/vendor-update.ts --verify` to the sweep's step 6. RS-14 has no offenders, because the repo has no code yet.

## The rows

| ID | Rule | Example | Check | Planned |
|---|---|---|---|---|
| RS-14 | Superseded by RS-15. | none | retired | |
| RS-15 | `scripts/sweep.ts` is the one list of the FULL sweep's steps. They run in order and stop at the first failure, naming it: (1) `cargo fmt --check`; (2) clippy (RS-3); (3) `cargo nextest run --workspace -j 2`; (4) `git diff --exit-code web/src/generated`; (5) the page's `tsc` and `biome check web scripts`; (6) `bun test scripts/`, then `bun scripts/vendor-update.ts --verify` (VND-3); (7) conformance on every SCOPE root, then LEDGER-COUNT; (8) Seam 2 with `--workers=2`. The Integration runs it as `heavy -q -- bun scripts/sweep.ts`, and GitHub Actions runs it on every PR. The page deploys only after it passes on `main`. A new step is added there and nowhere else. | none | review | scripts/sweep.ts |
| PSH-1 | Which pushes go, to which device and when is decided by one pure function, `plan_pushes` in `crates/compiler/src/pushes.rs`, over the model's Requires attention, each device's push settings, presence and quiet hours, what was already pushed, and now. Its module doc states ADR 0035's events table and ADR 0020's anti-spam rules. Every time it uses is a named default in the schema. It is tested by table tests (RS-13). | none | review | crates/compiler/src/pushes.rs |
| PSH-2 | A push sender is one module per service, `crates/daemon/src/push/web_push.rs` and `crates/daemon/src/push/pushover.rs`, each with `pub async fn send(out: &Outbound, instance: &Instance, push: &Push) -> PushOutcome`. `PushOutcome` is `Sent` or `NotSent(Line)`: a sender never returns an error and never panics. There is no `Pusher` trait; the seam is the endpoint the `Instance` names. | none | review | crates/daemon/src/push/pushover.rs |
| PSH-3 | Every outbound HTTP request of the daemon goes through one `Outbound` client, `crates/daemon/src/outbound.rs`, built once in `run`: reqwest without default features, rustls with `ring`, and one named timeout `const`. A Web Push payload is encrypted by `web-push-native` (aes128gcm, VAPID) and sent as the `http` request it builds. No other module builds an HTTP client. | none | review | crates/daemon/src/outbound.rs |
| PSH-4 | Push keys live only in the config directory at 0600, through the `Instance` (RS-10): `pushover.conf` (`PUSHOVER_USER_KEY`, `PUSHOVER_APP_TOKEN`), read at each Emergency push, and the Environment's VAPID key pair, made on the daemon's first start by `crates/store/src/push_keys.rs` when absent. No key, subscription endpoint or push payload reaches a log line, a response body or a Record (RS-11). | none | review | crates/store/src/push_keys.rs |
| PSH-5 | A Web Push payload is one schema type, `PushPayload { title, body, link }`, exported by ts-rs (GEN-1) for the service worker. A Normal push carries the Card's title. An Emergency push's text is built only from the effort's title, the one-line reason and the link, never from a Card (ADR 0035). | none | review | crates/schema/src/push.rs |
| PSH-6 | A push not sent shows as one line, `push not sent: <reason>`, on the alarm's Banner and its row, from the watchdog's kept state. The reason names the cause (no `pushover.conf`, the endpoint did not answer, refused with HTTP <n>), never a credential or a body. A Web Push answered 404 or 410 drops that device's subscription, and the device's line in the Sidebar reads `pushes off: subscription expired`. | none | review | crates/daemon/src/push/web_push.rs |
| PSH-7 | Pushes are tested in Seam 1 against the fake Web Push and fake Pushover endpoints the test instance's config names. A test asserts each request received (a Web Push decrypted with the fixture subscription's keys), the not-sent lines, and that nothing is sent when the endpoints are absent. The real services are proven once by hand at the end of the build. | none | review | crates/cli/tests/seam1/pushes.rs |
| BST-1 | The page keeps data in the browser only through `web/src/store/`: one IndexedDB database, `agent-flow`, opened by `web/src/store/db.ts`, with the object stores `environments`, `keys`, `snapshots`, `prepared` and `folds`, each read and written by typed functions in that folder. The theme is the one exception: the localStorage key `agent-flow:theme`, read by `web/src/store/theme.ts` before the first paint. | none | C5 | web/src/store/db.ts |
| BST-2 | `DB_VERSION` is one integer in `db.ts`. Each bump adds one step to `UPGRADES`, run in `onupgradeneeded`, and no step is edited after it ships. On `versionchange` the page closes the database, so another tab can upgrade. | none | review | web/src/store/db.ts |
| BST-3 | A snapshot is the last body of one read route this device fetched from one Environment, keyed by Environment, route id and params, and stored with the `protocol` it came under; a newer body replaces it. A snapshot under a protocol the page no longer speaks (N, N−1) is deleted, never migrated, and fetched again when its Environment is online. | none | review | web/src/store/snapshots.ts |
| BST-4 | The browser never stores a Secret Card value, a Pairing code after it is redeemed, an events, image or Prototype ticket, or an answer being written for an online Environment. A prepared answer is stored only while its Environment is offline, on the device that prepared it, and leaves only when Bernardo sends it (ADR 0034). | none | review | web/src/store/prepared.ts |
| BST-5 | Each Environment's device key is an ECDSA P-256 `CryptoKey` made with `extractable: false` by `web/src/api/deviceKey.ts`, and kept in the `keys` store beside its session id. The page asks `navigator.storage.persist()` at the first pairing. | none | review | web/src/api/deviceKey.ts |
| BST-6 | A 401 from an Environment (revoked, or 30 days unused) calls `forgetEnvironment(id, { keepRow: true })` in `web/src/store/environments.ts`, which deletes that Environment's key, session, snapshots and prepared answers, and marks its catalog row `pair again`. Removing an Environment on this device calls it with `keepRow: false`. Nothing else deletes an Environment's data. | none | review | web/src/store/environments.ts |
| BST-7 | The store is tested in Seam 2: an Offline environment's last state, a prepared answer kept and then sent, the clearing after a 401, and a snapshot from an older protocol dropped and fetched again. | none | review | test/seam2/environments.spec.ts |
| SW-1 | The service worker is one file, `web/src/sw/sw.ts`, built by Vite as `/sw.js`. It handles only `push` and `notificationclick`. On `push` it always calls `showNotification` with the `PushPayload`'s title and body and the link in `data`: there is no silent push, because WebKit drops every subscription of the origin after three. On `notificationclick` it focuses an open Board window or opens the link, only on the page's own origin. It has no `fetch` listener and uses no `caches`, `fetch(` or `importScripts(`. | none | C6 | web/src/sw/sw.ts |
| SW-2 | There is one registration per Environment: `/sw.js` with scope `/push/<environment>/`, holding one push subscription made with that Environment's VAPID public key and `userVisibleOnly: true`. Registering, subscribing, sending the subscription to the `push-settings` route and unregistering happen only in `web/src/api/push.ts`. When an Environment is forgotten (BST-6), its scope is unregistered. | none | C6 | web/src/api/push.ts |
| SW-3 | The manifest is `web/public/manifest.webmanifest`: `display: standalone`, start URL `/`, icons from `docs/design/` (ADR 0024). The worker and the manifest load nothing from another origin (DS-4). | none | review | web/public/manifest.webmanifest |
| SW-4 | Seam 2 asserts one registration per Environment's scope and the subscription each fake daemon receives. A real push of each level is proven by hand. The first service-worker ticket carries a build probe on the iPhone: two scopes subscribed in the installed page, both receiving a push. If it fails, it becomes main's ask, and the fallback is one VAPID key pair shared by every Environment, copied by the Release, with one registration at `/`. | none | review | test/seam2/push.spec.ts |
| REL-1 | The Release is `scripts/release.ts`, run as `bun run release`. Its steps are one ordered list, `STEPS`, each `{ id, run }`, in the spec's order: build, tree, plugins, shim and service, Re-read rule, serve, config seeds, restart and measure, pairing link. They stop at the first failure with one stderr line, `release: <step id>: <reason>`, and exit 1. A new step is added there and nowhere else. | none | review | scripts/release.ts |
| REL-2 | Every step is idempotent. A file is written only through `putFile(path, mode, bytes)`: atomically (temp and rename), only when its bytes or mode differ, printing `wrote <path>` or `unchanged <path>`. | none | review | scripts/release.ts |
| REL-3 | Every path comes from one function, `releasePaths(home)`: the versioned directory under `~/.local/opt/agent-flow/`, `current`, `previous`, the shim, the unit or LaunchAgent, and the config and state directories (ADR 0034). `--prefix <dir>` replaces the home in every path, and `--dry-run` changes nothing and prints each write it would make. No step joins a path under the home itself. | none | review | scripts/release.ts |
| REL-4 | The version is the workspace version plus the short commit. A versioned directory is never rewritten: when it exists, the tree step checks it and skips. `current` and `previous` flip by atomic symlink rename, and `--rollback` flips them back and restarts. A dirty tree is refused, except under `--prefix`. | none | review | scripts/release.ts |
| REL-5 | Outside its own directories the Release writes only: the plugin in Claude Code (user scope) and in Codex (`codex plugin add`); the shim; the unit or the LaunchAgent; one `@` line in `~/.claude/CLAUDE.md` and one block between agent-flow markers in `~/.codex/AGENTS.md`, each replaced in place and never duplicated, leaving every other byte as it was; and, on the Mac, `tailscale serve --bg`. On the box it only checks `svc:agent-flow` and prints the commands. Config seeds (the Allowed devices, the T3 address) are written only when absent, so a hand-edited file is never overwritten. | none | review | scripts/release.ts |
| REL-6 | After the restart, the Release waits for `agent-flow check` to exit 0 at the new version, then measures the daemon at rest (`VmRSS` on Linux, `ps -o rss` on macOS) against the schema's idle budget. On a failure it flips `current` back, restarts, checks again, and exits 1 with `release: <step id>: <reason>; rolled back to <previous>`. | none | review | scripts/release.ts |
| REL-7 | `--on mac` runs the Mac's Release over `ssh mac`: the Mac's clone fetches and checks out this tree's commit, detached, then runs `bun run release` there with its output streamed. It refuses a dirty tree or a commit that is not pushed. | none | review | scripts/release.ts |
| REL-8 | `scripts/release.test.ts` runs the whole Release with `--prefix <tmp>` and `--binary <prebuilt>`, with fake `claude`, `codex`, `systemctl`, `launchctl`, `tailscale`, `ssh` and `agent-flow` on PATH. It asserts the files written, a second run's `unchanged` lines, the marked line and block kept single, a hand-edited seed kept, and the rollback after a failed check. It runs in sweep step 6. | none | review | scripts/release.test.ts |
| VND-1 | `scripts/vendor-update.ts <commit>`, run as `bun run vendor:update <full sha>`, is the only writer of `vendor/mattpocock-skills/`. It fetches `github.com/mattpocock/skills` at that exact commit, never a branch or a tag, copies the ten skills named in `VENDORED` verbatim, each folder whole, and writes `vendor/mattpocock-skills.lock.json`: the repo, the commit and every file's sha256. It never commits or pushes; the PR is the review. | none | review | scripts/vendor-update.ts |
| VND-2 | It refuses unless the upstream LICENSE is MIT, and it rewrites only the marked Matt Pocock section of `NOTICE`, from that LICENSE. The Release copies `NOTICE` into the plugin tree. | none | review | scripts/vendor-update.ts |
| VND-3 | `bun scripts/vendor-update.ts --verify` checks every vendored file against the lock and fails on any changed, extra or missing file. It is a step of the sweep (RS-15), so a hand edit fails CI. | none | review | scripts/vendor-update.ts |
| VND-4 | `scripts/vendor-update.test.ts` runs against a local fixture repo, with no network: a good copy, a non-MIT LICENSE refused, and a hand edit caught by `--verify`. | none | review | scripts/vendor-update.test.ts |

## Considered options

- **A `Pusher` trait with an in-memory fake.** Rejected: RS-13 forbids mocking a trait, and the endpoint is already a seam.
- **The push plan inside the daemon.** Rejected: the hard rules (quiet hours, presence, escalation, gathering) would be tested only through Seam 1.
- **The `web-push` crate with its own client, or hand-written hyper-rustls.** The first was rejected because it brings OpenSSL and a second hyper. The second was rejected because it is more code for little gain.
- **One shared VAPID key and one registration from the start.** Kept only as the fallback: it puts the same private key on every machine.
- **Everything in IndexedDB, theme included, or T3's split** (one catalog document, plus localStorage for drafts). Rejected: the first flashes the wrong theme at start, and the second spreads storage over two places.
- **Keeping the last state readable after a 401.** Rejected: a revoked or 30-day-idle device keeps nothing from a session the daemon refused.
- **Review-only checks for storage and the worker.** Rejected: they are cheap bans of the same kind as C4.
- **Leaving a failed Release in place.** Rejected: on the Mac nobody watches it.
- **rsync of the box's tree to the Mac.** Rejected: the version must be a commit on both machines.
- **Pinning `26fa27a` or `49dd158`.** Rejected: their `domain-modeling` writes `GLOSSARY.md`, not `CONTEXT.md`.
- **Review-only for the Vendored skills.** Rejected: a hand edit hides in a large diff.
- **An install config and a prerequisites step now, so colleagues can install.** Bernardo chose to move the whole of installing by colleagues (each in their own tailnet) to a new ticket.

## Consequences

- **ADR 0038 is amended.**
  - The contract gains the areas PSH, BST, SW, REL and VND, and the checks C5 and C6 with their ledgers `docs/agents/ledgers/C5.txt` and `C6.txt`.
  - RS-15 replaces RS-14.
  - `scripts/conformance.test.ts` tests C5 and C6 on one good and one bad sample each.
- **The spec's five "no rule yet" mentions** now name these rows.
- **Build probe:** the first service-worker ticket proves two push scopes in the installed page on the iPhone. Bernardo installs the page and accepts two test pushes. A failure is main's ask, and the fallback is above.
- **REL-7 assumes** the Mac holds a clone of agent-flow with GitHub access.
- **Repo paths:** the Vendored skills live in `vendor/mattpocock-skills/`, and `NOTICE` at the root, which the Release copies into the plugin tree.
- **For main: a new ticket for installing by colleagues** at basalticware, each in their own tailnet. It covers:
  - an install config in place of the Release's constants (the owner's login, the tailnet, the Allowed devices, the `--on` hosts, the T3 address);
  - a prerequisites step;
  - the domain side: ADRs 0005, 0031 and 0034 assume one person (the gate on Bernardo's login, the repo under `bernardocabral04`, the page's default Environment being the box, `/e/<effort>` opening the box, the one-time steps).
- No new term in CONTEXT.md.
