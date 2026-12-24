---
status: accepted
ticket: decision:14 (effort agent-flow-2026-12-24, Room 14); accepted on 2026-12-24 (Sends 1 and 2)
date: 2026-12-24
amends: 0005 (a second gate, for localhost; Funnel is checked only on a tailnet), 0034 (the gate on localhost), 0038 (API-9 supersedes API-2)
---

# On localhost the pairing is the lock and the gate checks only where a request was sent; a daemon's address decides which of the two gates it runs

The gate of ADR 0005 asks Tailscale who is calling. An install with no Tailscale (ADR 0052) has nobody to ask: any program, account or web page on the computer can reach a loopback port, and an address of `127.0.0.1` proves nothing. Today such a daemon does not even start.

What already works without Tailscale is the device session of ADR 0034: every request is signed by a key that never leaves a paired browser, save the pairing ones, a CORS preflight, and those that carry a ticket a signed request minted.

Nothing here has been run on Windows.

## The decision

- **One gate per daemon, chosen by its address.** An install has one Way in (ADR 0056), and `serve_url` in the Instance config names it:

  | `serve_url` | Gate |
  |---|---|
  | `http://127.0.0.1:4480` | localhost |
  | `https://<name>.ts.net`, on any port | tailnet: ADR 0005, unchanged |
  | missing, or anything else | a live daemon does not start, and says why |

  Whether Tailscale is installed or running never decides it. A wrong edit locks out rather than opens: a proof is bound to `serve_url` (`session.rs`), so browsers paired at the other address are refused while the daemon is at this one. `agent-flow way-in`, which changes it on purpose, also ends every session, so that going back does not let an old pairing in (ADR 0056).
- **The gate on localhost** lets a request through when all of these hold:
  1. `Host` is exactly the listener's own address: `127.0.0.1:4480` for the API, `127.0.0.1:4481` for Prototypes.
  2. It carries no header that Tailscale or a proxy adds (`Tailscale-*`, `X-Forwarded-*`, `Forwarded`).
  3. Its `Origin`, when it has one, is the page's.

  This stops a page whose name was re-pointed at `127.0.0.1` (DNS rebinding), and a tunnel or proxy that publishes the port under another name. It proves nobody's identity. The device session does that, unchanged. A refusal names no path. This daemon never calls Tailscale.
- **The Pairing code** is shown in the terminal where `agent-flow pair` or the install ran, and on the Board of a paired browser. Nothing opens a browser with it: a program's arguments can be read by other accounts. It is never logged.
- **A tailnet on Windows.** The daemon in WSL asks the Windows Tailscale by running its `tailscale.exe`, for the whois and for the Funnel check at start. The install tries it from the service itself, not from a shell, before it accepts a tailnet. If it fails, the install says why and stays on localhost. The gate is never loosened instead.

## What is accepted

- **An impostor on the port.** The page proves itself to the daemon, but on localhost the daemon proves nothing to the page. If the daemon is stopped and another program holds the port, that program sees what the page sends, a Secret Card's value included. On Windows a program on the Windows side is enough, so the install tests the ports from there (ADR 0054). The guide says not to use localhost on a computer shared with an account the user does not trust.
- **An agent acting as the user.** Agents run in the user's account with full access. One can mint a Pairing code, pair itself and answer a Consent ask. By the code, this is already possible on a tailnet machine, where a local program can forge the headers. A consent proves that it came from a paired browser. It guards against mistakes, not against a hostile agent, which could do the action directly.
- **SSH.** Whoever can already log in to the computer can forward the port to another device and pair there.

## Considered options

- **The pairing alone, with no gate on localhost**, as T3 Code does. Rejected: the three checks cost little, and Jupyter and Syncthing check `Host` too.
- **Checking that the connecting program belongs to the same account.** Rejected: through WSL every caller looks local, so it would fail on Windows.
- **Encrypting secrets to a daemon key kept at pairing**, or the daemon signing every answer. Rejected for now: a program of the user's own account can read the files anyway, and an install is one person's (ADR 0053). Reopen it if a colleague shares their computer.
- **A push on every new pairing, or approval from a paired browser.** Rejected: neither stops an agent with full access.
- **A config field naming the gate, or detecting Tailscale.** Rejected: two values can disagree, and a stopped Tailscale would change the gate with nobody deciding.
- **On Windows, a tailnet without the device check, or no tailnet yet.** Rejected: the first makes a weaker second version of the tailnet's gate, and the second reopens ADR 0052.
- **The install opening the browser through a private file.** Rejected: it opens the default browser, which on a Mac may be Safari, where localhost does not work (ADR 0056).

## Consequences

- **Pattern contract.** API-9 supersedes API-2. API-3 stands.

  | ID | Rule | Example | Check |
  |---|---|---|---|
  | API-2 | Superseded by API-9. | none | retired |
  | API-9 | Every request passes two layers, applied once to the whole router in `api/mod.rs`: the gate, then the device session (ADR 0034: a request signed by the paired device key or, on the events, image and Prototype routes, one that carries a ticket such a request minted). A CORS preflight from the page passes the gate alone. The gate has one rule per Way in, read from the Instance's `serve_url` alone. Tailnet: ADR 0005's checks, unchanged. Localhost (ADR 0057): `Host` is exactly the listener's own `127.0.0.1` address and port, no header of Tailscale's or of a proxy is present, and an `Origin`, when there is one, is the page's. A live daemon whose `serve_url` is missing or is neither kind does not start. No handler checks either layer or reads a header the gate judges: it asks the gate what it found. Only the pairing routes skip the device session, by a flag in their `ROUTES` entry. Nothing skips the gate. | crates/daemon/src/gate.rs, crates/daemon/src/api/mod.rs | review |

  Offenders today:

  - `crates/daemon/src/gate.rs`: knows only the tailnet's rule, and a live daemon does not start without Tailscale.
  - `crates/store/src/instance.rs`: accepts a missing `serve_url`, and one that is neither kind.
  - `crates/daemon/src/t3_app.rs`: reads `X-Forwarded-For` itself to tell which device is asking.
  - Citations of API-2 to update: `crates/daemon/src/tickets.rs`, `crates/schema/src/routes.rs`, `crates/schema/tests/export_bindings.rs` and the generated types, `crates/cli/tests/seam1/gate.rs`, `crates/cli/tests/seam1/project_identity.rs`. The retired LOC rows keep naming API-2, as VRB-10 names a retired row.
- On localhost the asking device counts as this machine, so `hello` can offer T3's desktop app. On Windows the app is on the Windows side and is not found.
- The machines already on a tailnet keep their gate and their pairings.
- A tailnet on Windows ships unproven, and the guide says so (ADR 0054). WSL's source suggests that a service can start a Windows program; nobody has tried it here.
- **Terms in CONTEXT.md:** new, **Way in**; reworded, **Board**, **User**, **Allowed device**, **Allowed login**, **Paired device**.
