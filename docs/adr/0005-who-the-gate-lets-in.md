---
status: accepted
date: 2026-12-24
---

# Who the gate lets in, and what the daemon serves

This ADR holds only the rules the code enforces today and cites as ADR 0005. The full decision is in the private notes.

## The gate

Every request, on the API and on the Prototype listener, passes the gate first (`crates/daemon/src/gate.rs`). No route skips it. It lets a request through only if all of these hold, checked in this order:

1. Tailscale Funnel did not relay it: it carries no `Tailscale-Funnel-Request` header.
2. Its `Tailscale-User-Login` header, which `tailscale serve` adds, is exactly the **Allowed login**.
3. Its `X-Forwarded-For` header holds exactly one IP address.
4. A Tailscale whois names the device at that address, and the device's StableID is on the list of **Allowed devices**.

- **How it fails.** Any other case is refused with 403 and one line that says why. A whois that fails or takes more than 3 s lets nobody through. A device that whois names is kept for a minute; a failed whois is never kept.
- **The Allowed login** is one login, alone on a line, in `allowed-login` in the config directory. With the file missing, unreadable, empty or holding more than one login, every request is refused, with a line that names the file and what to write. A request relayed by Funnel is refused before the file is read, so it never learns the path. No login is compiled in.
- **The Allowed devices** are the StableIDs in `allowed-devices`, beside it, one per line. The refusal of an unlisted device gives the line that would add it. A missing list allows none.
- Neither file is kept in memory, so an edit counts from the next request, with no restart. Blank lines and lines starting with `#` are ignored. The Release writes each file only when it is absent: the list with no device, the login from the one Tailscale gives the machine. When there is no login to write, or the file there does not hold exactly one, a live Release stops before it points `current` at the new version. A dev Release writes no login.
- **Funnel at start.** A live daemon refuses to start while Funnel is on for the address it is served at, or when it cannot check.

After the gate, every request but a CORS preflight from the page also needs the session of a paired device, a ticket that session minted, or, to pair, a Pairing code (ADR 0034).

## Writes

- A write is a POST. Its `Origin` must be exactly the page's and its `Content-Type` `application/json`; a wrong one of either is refused with 403. A method the path does not take is refused before that, as `invalid`.
- A write names what it acts on by id (effort, room, Card, ask, device). An image's id encodes its path, and the image rule below decides whether it is served.
- No cookie authorises anything.

## What is served

- **A Document** is served only when the compiled effort lists it. The live file must sit, by its real path, inside the effort's repo or scratch directory; when it is gone, the daemon's own copy is served.
- **An image** is a PNG, JPEG, WebP, GIF or SVG file inside the effort's repo or scratch directory, by its real path, or its copy (ADR 0012). A raster type is checked by its first bytes; an SVG must be UTF-8 text that holds `<svg`. It carries `default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; sandbox`, so an SVG opened alone runs nothing.
- **A Prototype** is the one file the room's Record names, at its current version, inside the effort's scratch directory, or its copy. It has a listener of its own. Every answer there carries `sandbox allow-scripts allow-forms; default-src 'none'`, with inline scripts and styles and embedded images and fonts allowed, no form target, and `frame-ancestors` for the page alone. The page frames it with only `allow-scripts allow-forms`, and listens to no message from it.
- **The page's own policy** (`web/public/_headers`) is `default-src 'none'`: scripts and styles only from its own origin, connections and images only from itself and the tailnet's addresses (and the drawings it makes, as `blob:` images), frames only from the tailnet's addresses, and nobody may frame it.
- An image, a Prototype and the page also carry `nosniff`.

## Sends

- **A Send is never consent.** It carries the answers to a room's Cards. Consent is asked and answered only as an ask of main's (ADR 0026).
- **No credentials in a staged item or a Send.** Text holding a word that starts with `sk-`, `ghp_`, `github_pat_`, `AKIA`, `xox` or `glpat-`, or a `-----BEGIN … KEY` header, is refused before it is stored. The check reads prefixes only, so a commit SHA passes.
