---
status: accepted
ticket: decision:08 (effort agent-flow-2026-12-24, Room 08); accepted on 2026-12-24 (Sends 1 to 3)
date: 2026-12-24
amends: 0034 (the page also dials localhost and any tailnet; no default Environment; a daemon updates by itself), 0005 (the page's own policy)
---

# Every User opens the one hosted page, which may dial a daemon on localhost or on any tailnet; a link always names its Environment; the page warns a daemon that is behind and refuses one too old

A colleague's daemon is on their own computer, reached over localhost, or over a tailnet of their own (ADR 0052). The hosted page's policy named one tailnet only, its default Environment was one machine, and the daemon accepts one page origin. Either the hosted page learns to dial those daemons, or each daemon serves a page of its own.

What browsers do is read from specs, vendors' docs and source. Nothing here has been run in a browser.

## The decision

- **One page for everyone:** `https://agent-flow.basalticware.com`. No daemon serves UI, as ADR 0034 says. The daemon still accepts that one origin, fixed in the binary.
- **What the page may dial.** Its policy (`connect-src`, `img-src`, `frame-src`) allows `http://127.0.0.1:4480` and `http://127.0.0.1:4481` (ADR 0054's fixed ports) and any `https://*.ts.net` name on any port.
- **One address per install.** Localhost by default. A User who chooses their tailnet uses that address on every device, the daemon's own computer included. Changing it later means pairing again. On localhost, Prototypes are at `127.0.0.1:4481` itself, not at the port `tailscale serve` gives them.
- **Browsers on localhost.**
  - Chrome, Edge and Firefox ask the User once for access to this device. The pairing page explains this before the prompt appears and waits for the answer. When it is refused, the page says how to allow it, or what to ask of the company.
  - Safari blocks the call. The page asks for the link to be opened in Chrome, Edge or Firefox.
  - A company can block or allow the access by policy. It is part of what the company is asked (ADR 0052), and a refusal reopens this decision.
- **A link always names its Environment.** `/e/<effort>` and the page's default Environment are gone. A link without an Environment opens the Environment list, with a line that says the link is incomplete. The daemon always puts its own Environment in a push's link.
- **Versions.** The daemon updates by itself. The page checks its protocol on connecting:

  | The daemon's protocol | On the page |
  |---|---|
  | N | works |
  | N−1 | works, with a warning to update |
  | older | cannot be used; the page says how to update |

  A page with a new protocol is published before a daemon with it reaches anyone. An open tab older than its daemon asks to be reloaded; it does not blame the daemon.
- **Who trusts whom.** Cards, answers, consents and secrets go straight from the browser to the daemon, never through the page's host. But the page shows and sends them and signs with the device's key, so a User trusts whoever publishes it, and whoever holds its hosting account and domain. The guide says so. It also says that the page's host can see a link's path when the link is opened or reloaded, and that the path holds the repo's name and may hold a Document's.

## Considered options

- **A page the daemon serves**, on localhost and on the User's tailnet. Recommended by the room: it needs no permission, works in Safari, and leaves the publisher's account out of the trust. Not chosen: the page stays one, and no machine serves UI. The costs are the browser's prompt, no Safari on localhost, and the trust stated above.
- **The daemon's page on localhost and the hosted one on a tailnet**, or both at the User's choice. Rejected: two paths to test and explain.
- **`/e/<effort>` opening the Environment that has the effort**, or a default set in each build. Rejected: a link always names its Environment.
- **The path after a `#`**, so that the host never sees it. Recommended by the room and not chosen; the guide states what the host sees.
- **Localhost and a tailnet at once.** Rejected: two entry rules live in one daemon.
- **At least 30 days between protocol changes, or old pages kept published.** Not needed when the daemon updates by itself.

## Consequences

- **Probe first.** Before the rest is built, a published test page calls a loopback server in current Chrome, Edge and Firefox: the prompt, a slow answer, a refusal, `fetch`, `EventSource`, an image and a frame, and `127.0.0.1` as a policy source. If one of the three cannot do it, this decision is reopened.
- The page's request timeouts run while the prompt is open, so an unanswered prompt would read as "did not answer". The pairing page must wait for the permission first.
- Over plain http a browser keeps six connections to the daemon, and each Board tab holds one for events. The tabs must not use them all; how is left to the spec.
- Install, push and stored keys should work as they do today, because the origin is still the hosted one.
- The wider policy applies to the publisher's own machines too. They stay on their tailnet, at the addresses they have.
- How the daemon updates by itself, and on which machines, is ticket 09's. Who gets in on localhost is ticket 14's.
- Changes: `web/public/_headers`, `web/src/config.ts` and `router.tsx` (the default), the pairing page, `Instance::prototype_url`, `crates/compiler/src/pushes.rs`. API-3's one origin and DS-4 stand.
- **Term in CONTEXT.md:** **Board** (reached over a tailnet or localhost).

## Amendment, 2026-12-24: what the browsers did when tried

A probe ran a real public https page against a throwaway loopback server, on Linux, in Chrome 158 and 159, Edge 159 and Firefox 160 and 162. All three can do it: `fetch`, a POST with a preflight, `EventSource`, an image and a frame, with `127.0.0.1` as a policy source. The decision stands. Where the text above says otherwise, read:

- **Firefox asks once only when the User ticks its "Remember" box**, which starts unticked. Without it, it asks again in each new tab, after a restart, and on a reload once a loopback frame has loaded. The pairing page says to tick it.
- **The first call goes alone.** The page makes one call, with no short timeout, and makes no other until it is answered. In Firefox a second call during the prompt makes the first one fail.
- **Chrome and Edge refuse by themselves** after three dismissals, or four prompts left unanswered. The page treats that as a refusal and says how to undo it.
- **Safari is told by its name**, not by asking for the permission's state: WebKit answers that it would prompt, then blocks.
- Six event streams did block every further call, so the limit on connections is real.

Still unproven: Windows and WSL's relay, a company's policy, and Safari itself. Headless browsers refuse without a prompt, so the sweep cannot cover the prompt.
