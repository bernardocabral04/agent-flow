---
status: accepted
ticket: 07
date: 2026-09-25
---

# Records in, fixed views out: the Board compiles each effort into one model

Agents never tell the Board how anything looks. They publish Records, structured content that carries meaning only, and the Board owns every layout. The "compiler" is a projection. The Board compiles everything it knows about an effort (Records, Sends, Documents, git, the harness's records, and whatever ticket 10 adds) into one effort model. The model is a pure function of those sources and a moment in time, and every view renders it. The Mac graph, the phone list, the "you are here" strip and home's Requires-attention list are four views of one model, so they cannot disagree. The scrubber is the same compile run at an earlier moment. Anything a Record cannot express goes into a Prototype, which already runs sandboxed on its own origin (research 05).

## The rules

- **One writer per file.** Each room writes only its own Record. The Board writes only Sends and its own display state (Settled and the like). Any status file ticket 10 introduces gets one file per writer, never a shared ledger like today's INDEX.md. The drawing subagent writes a Prototype's HTML file, and the room's Record points to it.
- **Written through the command, checked twice.** Agents never edit Record files by hand. They write through the Board's command, which validates the merged result, writes atomically, and on failure prints a one-line error and leaves the file unchanged; grill-with-ui's `patch` is the model (research 02). The Board re-validates everything it reads. A Record that fails, or a Document or ticket the compiler cannot parse, shows as a broken card or node carrying its error. It never produces a blank page or a node that silently disappears.
- **The compiler keeps nothing.** The effort model is always rebuilt from sources. Caches are allowed only when they can be rebuilt. A compiler fix therefore corrects every past moment too.
- **Versioned Records, upgraded on read.** Every Record carries its schema version, stamped by the command. Changes are additive where possible. A breaking change ships a pure upgrade from the old version, which the compiler applies on read. Files on disk are never rewritten, so a settled effort replays under any later Board.
- **One safe Markdown subset.** Every agent-written string in a Record, and every Document, is Markdown with no raw HTML and no images. Links go only to http(s) addresses or to the effort's own Documents; the compiler rewrites links to effort files into Board Document links. External links open in a new tab and send no referrer. The compiler parses Markdown into a tree of allowed nodes, and anything outside the allowed set becomes plain text. The views build the page from that tree and never create an HTML string, so no sanitizer is involved.
  _Amended 2026-10-24 by ADR 0012: an image (`![alt](path)` naming a PNG, JPEG, WebP, GIF or SVG file) is an allowed node, shown from the Board's image route, which serves only files inside the effort's repo or scratch dir; an http(s) or `data:` image is still text._
- **Live by notification.** Each open page holds one event stream that says which model changed. The page re-fetches only what changed and reconnects on its own after a Board restart or when the phone wakes.
- **Code shape, mirroring claupit.** TypeScript throughout. One schema package, holding the runtime validator and its types, is imported by the command, the compiler and the views, and the agents' docs are generated from it. The views are React and built with Vite into static files the Board serves. The runtime and where the code lives belong to ticket 12.

## Considered options

- **Agents write page layouts in a JSON DSL**, alone or as "custom panels" next to Records. Rejected. It would make every room spend tokens on layout and make every room look different. The phone layout would become the agent's job, and it would add a second path from agent output to markup. The Prototype already gives agents flexibility, sandboxed.
- **A build step compiling JSON to static HTML.** Rejected. Staging answers, Send, the graph's pan and collapse, and the scrubber all need client code and data anyway, so this ends up with both a compiler and a client, recompiling on every patch and every Send.
- **No compile step; the browser reads each source.** Rejected. It would move markdown and git parsing into the browser and let each view build its own idea of the effort.
- **Snapshotting the model on every change for the scrubber.** Rejected. Snapshots would freeze compiler bugs into history, and old snapshots would need old views. The price of rejecting it is that every source must be durable (see Consequences).
- **Plain escaped text** (grill-with-ui's `esc()`). Rejected: it flattens the code blocks, lists and paths rooms write. **HTML sanitized with DOMPurify** (claupit's approach) was also rejected: an allowed-node tree leaves no HTML string for a sanitizer bug to let through.
- **Agents writing Record files directly, with validation only on read.** Rejected: a bad write would surface only when Bernardo opens the page.
- **Polling the whole state every second** (grill-with-ui) and **pushing model diffs over a WebSocket.** Both rejected: the first is too heavy for a 40-agent effort on a phone, and the second is more complex than the Board needs.
- **grill-with-ui's vanilla, no-build page.** Rejected: it fits one room, not a router, a collapsing graph, a scrubber and a phone list.

## Consequences

- Ticket 10 must provide sources that are durable and timestamped. Anything that vanishes today, such as harness subagent records, worktrees, and the main session's own files, must be copied somewhere that lasts, or the scrubber and the Settled shelf lose it. Any status file ticket 10 adds follows the one-writer rule and goes through the command.
- Ticket 08 defines the room Record's card schema and actions inside this frame. Sends stay the Board's own file, and a room acknowledges them in its Record.
- Ticket 11's board CSP can stay `script-src 'self'` without `'unsafe-inline'`, because no agent string ever becomes HTML on the Board's origin.
- Ticket 13 owns all visual layout, including keeping graph nodes in place while the scrubber moves. Node positions are the view's concern and are not stored in the model.
- The matt skills that write Records will call the Board's command and follow its generated docs, rather than editing JSON by hand.
