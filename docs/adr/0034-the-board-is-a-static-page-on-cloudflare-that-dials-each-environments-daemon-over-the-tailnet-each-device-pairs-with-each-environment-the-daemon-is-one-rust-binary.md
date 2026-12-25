---
status: accepted
ticket: decision:16 (new-flow-plugin-2026-12-11); accepted by Bernardo on 2026-12-11 (Sends 1 to 7)
date: 2026-12-11
amends: 0005 (the origin, a device session on every request, cross-origin writes), 0006 (no Node runtime for the daemon), 0029 (the Release in every Environment, a Rust binary, the page published by CI, `svc:agent-flow` serves the API only, no `board.` redirect), 0030 (the Mac's T3 is a background service), 0031 (an Environment joins per device; last known state per device), 0032 (old `board.` links end at the Cutover)
---

# The Board is a static page on Cloudflare that dials each Environment's daemon over the tailnet; each device pairs with each Environment; the daemon is one Rust binary

ADR 0031 settled what the Board does: it shows every Environment's efforts in one view at `agent-flow.basalticware.com`. Only Bernardo, from an Allowed device, may use it, and nothing passes a third party in clear. This ADR settles how the Board is built.

Research 14 found two hosting shapes that keep the promise: tailnet only, and a static page whose browser dials each daemon, which is T3's model. In room 11, Bernardo said the hosting "works differently, with no UI served by the machine". In this room he added that "the daemon must be efficient and not waste the machine's resources".

The room started from two machines, as they were on 2026-12-11:
- **The box.** Its Tailscale can serve a Service. matt-board's daemon has run for 10 days at **680 MB RSS** and 3.5 % CPU; `t3 serve` uses 106 MB.
- **The Mac.** It runs `tailscale serve`, and has no `cargo` and no `t3` CLI. Its T3 is the server bundled in the T3 Code app, which lives only while the app is open.

## The decision

```mermaid
flowchart LR
  CF[agent-flow.basalticware.com<br/>static files only, Cloudflare] -.page.-> B[Browser on a paired Allowed device]
  B -->|tailnet: gate + device key| D1[box daemon<br/>svc:agent-flow]
  B -->|tailnet: gate + device key| D2[Mac daemon<br/>:8446]
  D1 --> T1[T3 on the box]
  D2 --> T2[t3 up on the Mac]
  GH[GitHub Actions on main] -->|wrangler deploy| CF
```

- **The Board is a static page.**
  - `agent-flow.basalticware.com` serves only HTML, JS and CSS, as a Workers custom domain on the `basalticware.com` zone.
  - No daemon serves UI.
  - The page is installable (a PWA manifest), so an iPhone can keep it on its home screen. Safari exempts home-screen apps from its 7-day storage wipe.
- **The page is published by GitHub Actions** on every push to `main` of `bernardocabral04/agent-flow`, with `wrangler deploy`.
  - The Cloudflare token lives only in the repo's secrets, never on a machine. A Workers token is account-wide: it could also change the zone's other Workers.
  - The page is always the newest version.
  - The Release does not publish it.
- **The browser dials each Environment's daemon directly, over the tailnet**, as T3's client does. There is no relay and no hub, and no daemon is special.
  - **The box** serves its API at the Tailscale Service `svc:agent-flow` (`https://agent-flow.tailce967b.ts.net`), with Prototypes on `:8447` (ADR 0029).
  - **The Mac** serves its API at `https://bernardos-macbook-pro.tailce967b.ts.net:8446`, with Prototypes on `:8447`. Its Release sets these up with `tailscale serve --bg`.
  - Through Cloudflare pass only the static files. No Card, answer, consent, Secret Card value or Record goes that way.
  - Each daemon accepts cross-origin requests only from `https://agent-flow.basalticware.com`.
  - Each daemon's Prototypes carry `frame-ancestors` for that origin.
- **Every request passes two checks.**
  - **The gate of ADR 0005, unchanged**, in every daemon: it arrives through `tailscale serve` with Bernardo's Tailscale login, and a whois names an Allowed device.
  - **A device session** for that Environment.
- **Pairing.** Each device pairs with each Environment, and that pairing is how an Environment joins the Board on that device.
  1. A **Pairing code** is single-use and valid for 10 minutes. It comes in a link, `https://agent-flow.basalticware.com/environments/add#<API address>&<code>`, from one of three places:
     - `agent-flow pair` on the Environment;
     - the end of a Release;
     - "Pair another device" on a device that is already paired, which also shows the link as a QR code.

     The address and the code sit after the `#`, so they never reach Cloudflare.
  2. The page shows the daemon's hostname, Environment id and version. Bernardo names the Environment (the hostname by default) and confirms.
  3. The browser creates a non-extractable WebCrypto key and sends its public half with the code. From then on it signs every request with that key, as T3 does with DPoP. A copied session is useless without the key.
  4. Live events use a short-lived ticket, because an `EventSource` cannot carry headers.
  5. A session expires after 30 days unused, and the device pairs again.
  6. The Sidebar lists, for each Environment, the devices paired with it, each with "Revoke". `agent-flow pair revoke` does the same from the terminal.
- **What each browser keeps.**
  - The Environment list (names, ids, addresses), like T3's connection catalog.
  - The last known state of each Environment, never secrets.
    - An Offline environment shows as this device last saw it, "offline since …".
    - An Environment this device has never seen online shows only as a Sidebar line, "offline, not yet seen on this device", with no efforts.
  - Answers prepared for an Offline environment. When it is back, the Card shows the answer ready and Bernardo sends it: nothing leaves by itself. A prepared consent still needs the hold.
  - A Secret Card is filled only while its Environment is online. Its value is never stored in the browser.
- **What each Environment keeps.** Records, Send and ask logs, secrets and its pairing sessions all stay in their Environment. Nothing is stored centrally.
- **Addresses.**
  - An effort's link names its Environment: `/e/<environment>/<effort>`. The same repo in two Environments on the same day gives two efforts with the same id (ADR 0031).
  - A link without an Environment, `/e/<effort>`, opens the box's effort. The Legacy efforts live there (ADR 0032).
- **Versions.**
  - Each daemon's API carries an integer **protocol** number. It rises only on a change that breaks the API. The Release version travels beside it, only to be shown.
  - The page speaks protocols N and N−1.
  - A daemon on N−1, or with an older Release, works and shows "behind".
  - An older one shows offline, "needs a Release".
- **The daemon is one Rust binary, `agent-flow`.**
  - `agent-flow daemon` is the service. Every other subcommand is a verb the agents run (`room create`, `ask pending`, `secret take`, `pair` …).
  - The Records schema and compiler are in Rust. The page stays TypeScript, with its types generated from the Rust so the two never drift.
  - The T3 reach (ADR 0030) is a Rust client of T3's WebSocket RPC.
  - **Budget:**
    - no UI;
    - no polling: it reacts to T3's pushes and to file-system events on Records;
    - lazy: it compiles an effort's view only when a browser subscribes to it or an alarm rule needs it, and reads a Settled or Legacy effort only when it is opened;
    - at rest, **≤ 30 MB RSS and about 0 % CPU**. The Release measures this and fails above it. The service carries `MemoryMax=64M`.
- **The Release runs in each Environment** (ADR 0029, 0031).
  - It builds the binary with `cargo build --release` on its own machine. The Mac gets Rust once, through `brew install rustup`.
  - It installs the plugin into that machine's `~/.claude` and `~/.codex` and puts the binary on PATH.
  - It uses the same XDG paths everywhere: `~/.local/opt/agent-flow/<version>`, `~/.local/state/agent-flow`, `~/.config/agent-flow`.
  - The service is `agent-flow.service` (systemd) on the box and the LaunchAgent `agent-flow` (`launchctl kickstart -k`) on the Mac.
  - On the Mac it also sets up the `tailscale serve` ports.
- **The Mac's T3 becomes a background service.**
  - `t3 up --no-connect --no-lan` runs over the same `~/.t3`, so the Mac keeps its Environment id and threads. Never `--yes`, which turns on T3 Connect on a new machine.
  - The `t3` CLI is installed at the same version. The desktop app becomes a remote-only client, so the two never run over the same base.
  - With the Mac awake, Main down reads as on the box (ADR 0030). With the Mac asleep, it is an Offline environment.
- **There is no `board.` redirect.** Bernardo retires the old links at the Cutover:
  - `svc:board` stops being served, and deleting it in the Tailscale console is his step;
  - the Mac's `board.tail` redirect (`com.bernardo.board-redirect`) is removed.

## Considered options

- **A hub on the box**, where the box daemon serves the API and the Mac's daemon dials it. Recommended by the room, but Bernardo chose T3's model: no daemon is special, and no Environment's data sits in another Environment.
- **The box serving the UI**, either behind a door at `basalticware.com` that redirects to the `ts.net` name, or as a real origin on the tailnet with its own certificate. Rejected: Bernardo wants no UI served by the machine. The real origin would also need a token with DNS edit rights over the whole `basalticware.com` zone (MX and the zone's other sites) on that machine.
- **A hosted app or tunnel through Cloudflare** (research 14, options 1 and 2). Rejected by ADR 0031: Cards, consents and secrets would cross Cloudflare in clear.
- **The Environment list kept on the box, or merged from every daemon.** Recommended by the room, but Bernardo chose a list in each browser, as T3 keeps one.
- **No pairing, with the gate as the only lock.** Recommended by the room, but Bernardo chose pairing as well. A plain bearer token, with or without expiry, was rejected: a copy of it gets in.
- **The Mac's T3 left as the desktop app, with a closed app read as Offline.** Recommended by the room, but Bernardo chose the background service, so the Mac's agents survive the app closing.
- **A Node or Bun daemon with a 150 MB budget, a compiled Bun binary, or Go.** Bernardo asked for Rust and 30 MB. A JS runtime sits near 30 MB before any work.
- **The Release deploying the page, or a deploy by hand.** Rejected. The first puts an account-wide Workers token on a machine, and the second leaves the page behind `main`.
- **Semver for compatibility, or a `board.` redirect kept until retired or for 90 days.** Rejected for one integer protocol, and for retiring the old links at the Cutover.
- **macOS paths (`~/Library/Application Support`).** Rejected: two code paths.

## Consequences

- **ADR 0005 is amended.**
  - The Board's page origin is `https://agent-flow.basalticware.com`. The gate still guards each daemon's API at its tailnet address.
  - Writes come cross-origin from that one origin, so `Sec-Fetch-Site: same-origin` is no longer required. `Origin`, `Content-Type` and the ids-only rules stay.
  - Every request also carries a signed device session. Cookies still authorize nothing.
- **ADR 0006 is amended.** The daemon is a Rust binary, not the system Node.
- **ADR 0029 is amended.**
  - A Release runs in every Environment (launchd on the Mac) and builds Rust.
  - The code is **rewritten** in Rust ticket by ticket, not ported. matt-board's TypeScript (`server/` ~16k lines, `command/` and `schema/` ~8k) and its test cases are the reference.
  - `svc:agent-flow` serves the box's API and Prototypes, not a UI.
  - The page is published by CI.
  - Step 5 of the Cutover, the `board.` redirect, is gone.
- **ADR 0030 is amended.** The Mac's T3 is a `t3 up` service. The T3 reach on each Environment uses its own T3.
- **ADR 0031 is amended.**
  - "Approved from an Allowed device" now happens per device, by pairing. Removing an Environment is per device, too.
  - The last known state of an Offline environment is what this device saw.
  - Room 16 decides that a prepared answer waits in the browser of the device it was prepared on.
- **ADR 0032 is amended.** Old `board.…` links stop at the Cutover.
- **Bernardo's one-time steps:**
  - create the Cloudflare token (Workers and the custom domain on `basalticware.com`) in the dashboard, on the Mac; an agent stores it in the repo's secrets through a Secret Card;
  - create `svc:agent-flow` in the Tailscale console;
  - accept Chrome's local-network prompt once per device;
  - pair each device with each Environment;
  - add the page to the iPhone's home screen;
  - delete `svc:board` after the Cutover.
- **Probes the build carries:**
  - the Mac's `t3 up` reusing the desktop app's Environment (otherwise the Mac starts a new Environment and the old threads stay in the app);
  - whois against the Mac's Tailscale (with `tailscale whois --json` as the fallback);
  - the Rust T3 WebSocket RPC client;
  - the 30 MB budget.
- **Each daemon sends its own alarms and pushes.** An Offline environment sends none (ADR 0031).
- **Terms in CONTEXT.md:**
  - new: **Paired device**, **Pairing code**;
  - reworded: **Board**, **Environment**, **Offline environment**, **Allowed device**, **Release**, **Cutover**.
- **Facts:**
  - research 14.

## Amendment, 2026-12-14: the Mac's T3 is `t3 service install`, and the app is a remote-only client paired to it

Ticket 82 ran the Mac's Release and its T3 build probe on T3 0.1.16. Two facts changed the Mac's T3, and Bernardo chose option A for the second. Where the text above says `t3 up` (the diagram, "The Mac's T3 becomes a background service", "ADR 0030 is amended", "Probes the build carries"), read it as this section says. Nothing else in this ADR changes.

- **The service is `t3 service install`.** On T3 0.1.16, `t3 up --no-connect --no-lan` installs no service. `t3 service install` does, over the same `~/.t3`, so the Mac keeps its Environment id and threads; it is also T3's update of an installed service, followed by `t3 service restart`. The Release runs it only with `--t3-service` and only while the desktop app's own server does not answer, and claims it only once `t3 status --json` reads the service installed at the app's version, T3 Connect off or unavailable, and the LAN off with no host override (`scripts/release.ts`, `t3Service`). Never `--yes`, as before.
- **The desktop app is a remote-only client of the service** (option A). With the service on `~/.t3`, T3 0.1.16's app refused to open on that home ("This T3 home is unavailable"), offering `t3 service uninstall` or a separate `T3CODE_HOME` paired with the running server. Ticket 82 took neither: the app keeps `~/.t3`, its own local Environment is turned off, and it is paired to the service as a remote client, so only the service runs a T3 server over that data. With the app closed, the service still holds the Mac's threads and answers; Bernardo opens the app when he wants to see and act on them.
- **The probe's result** (2026-12-14): the Environment id was unchanged; the service held the Mac's threads; with the app quit, the service and `agent-flow check` still answered; reopened, the app connected to the service on `127.0.0.1:3773` and showed the threads of the Mac and of the box.

## Amendment, 2026-12-18: the idle budget counts the memory the daemon allocates, 20 MB

The Release of ticket 39 to 42 failed its measure twice: 41.2 MB, then, after ticket 41 cut the daemon's own memory, 33.3 MB. The verified Release itself read 32.3 MB at rest on that day's state. About half of it was the binary's file-backed pages (15.6 MB `RssFile` beside 16.7 MB `RssAnon`), which are shared and reclaimable, and which move with what code a read touched and with the machine's memory pressure. A `VmRSS` limit measured mostly those pages. Bernardo chose option A. Where the text above says "≤ 30 MB RSS", read:

- at rest, **≤ 20 MB of the memory the daemon allocates**: `RssAnon` on Linux, and the physical footprint on macOS. The binary's file-backed pages are left out. The CPU budget, about 0 % (under 1 % over 10 s), is unchanged. The Release measures both and fails above either. The service still carries `MemoryMax=64M`, which bounds the whole resident set.

RS-9 (the budget test) and REL-6 (the Release's measure) follow this. Nothing else in this ADR changes.

## Amendment, 2026-12-21: the Mac's idle budget is 40 MB of physical footprint

The Mac's Release of 84e063d failed its measure at 32.2 MB of physical footprint against 20 MB, and rolled back to 1ca4674, which reads about 34 MB and runs well. On macOS the physical footprint counts memory that Linux's `RssAnon` leaves out, so one number does not serve both machines. Bernardo chose option C. Where the amendment of 2026-12-18 says "≤ 20 MB of the memory the daemon allocates", read:

- on Linux, **≤ 20 MB of `RssAnon`**, unchanged;
- on macOS, **≤ 40 MB of physical footprint**.

The CPU budget, under 1 % over 10 s, is unchanged on both. A later ticket lowers the daemon's memory on macOS, and a further amendment may then tighten the Mac's figure. RS-9's Seam 1 budget test runs on Linux and keeps 20 MB. REL-6 (the Release's measure) follows this.

## Amendment, 2026-12-23: the Release measures the daemon once it is calm

The box's Release of 1e4c9c4 read 26.9 MB and rolled back; the same Release passed at 9.1 MB on its next run. On a copy of the live state, a Board page that reconnects right after the restart reads everything and takes the daemon to 24-32 MB for 4 to 10 s, then 11-14 MB. The Release's one reading, 10 s after `agent-flow check` passed, could catch that burst (that a page was open in the failed run is inferred). Bernardo asked for the measure to wait until the daemon is calm.

- After `check` passes, the Release waits for **five CPU readings of 2 s in a row under 1 %**, for at most **60 s**. The 10 s run is longer than the widest gap between a page's tries when the daemon was away for up to 15 s.
- It then measures **once**, as before: the same 10 s window and the same budgets. A daemon that never came to rest is measured all the same, and the line says so.

What stays possible: a page that comes back during the measure, or after the daemon was away for more than 15 s, can still put its burst in the figure. REL-6 follows this.

## Amendment, 2026-12-23: the box runs the sweep and publishes the page

GitHub no longer runs this repo's Actions on a push. The page could no longer be published, although every sweep already ran on the box before a merge. Bernardo chose option A. Where the text above says that GitHub Actions publishes the page on every push to `main`, that the Cloudflare token lives only in the repo's secrets, and that a deploy by hand is rejected, read (this also amends ADR 0038's "GitHub Actions runs the same script on every PR"):

- **One command on the box publishes the page:** `bun run publish:page`. It takes only `main`'s own tip, runs the FULL sweep with `--strict` on it, builds the page, publishes it with a pinned `wrangler`, and reads the live files back. A failing sweep publishes nothing, so the page still never carries a commit that did not pass.
- **It is the only path that publishes.** The workflow keeps the sweep alone, started by hand (`workflow_dispatch`); its `deploy` job is gone.
- **It uses the box's own `wrangler` sign-in.** No new credential is put on a machine. The command never prints or stores it.
- **The page can sit behind `main`** until someone runs the command. Main runs it after each merge.

What stays: the Release does not publish the page, and only static files cross Cloudflare.

Not chosen: a self-hosted GitHub runner on the box, which would let a workflow file run code there; and leaving CI as it is with a publish by hand, which skips the sweep's guard.

## Amendment, 2026-12-25: the Board's address is `board.agent-flow.basalticware.com`

Bernardo gave `agent-flow.basalticware.com` to another site. The Board moves to `https://board.agent-flow.basalticware.com`, and every ADR that names the old address means the new one: 0031, 0034, 0038, 0053, 0056 and 0062.

- **One origin, as before.** A daemon answers the new address alone from the Release that carries this, and the page published before it is refused from then on. No redirect stays behind.
- **Every device pairs again**, with every Environment. A device key and what the browser keeps belong to an origin, and neither can be moved. An answer that was prepared and not sent stays behind with the old page.
- **The order is page, then daemons, then pairing.** Publishing the page takes the old address off this Worker, because `wrangler deploy` leaves a Worker with the custom domains `wrangler.jsonc` names and no others.
