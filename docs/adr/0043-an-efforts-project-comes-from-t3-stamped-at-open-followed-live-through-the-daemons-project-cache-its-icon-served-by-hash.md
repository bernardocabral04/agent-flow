---
status: accepted
ticket: decision:02 (effort agent-flow-2026-12-15, Room 02)
date: 2026-12-15
amends: 0012 (a second image route, for a Project's icon)
---

# An effort's Project comes from T3: stamped at open, followed live through the daemon's project cache, its icon served by hash

The Board named an effort by `basename(repoRoot)`. For a T3 worktree that is the worktree folder and its hash (`effort-backend-339657ab2088acf5`). Each effort now shows its **Project**: the T3 project its main belongs to, with T3's name and icon. An effort without one is named by its **Repo name**. Research 01 (`.scratch/project-identity/research/01-t3-project-identity-and-icon.md`) gives the T3 facts this rests on.

## The rules

- **Stamped at open.** `open` adds an optional `project: {id, title}` to main's `open` line. It takes it from the daemon, which reads main's thread's `projectId` on T3's shell. When the daemon cannot say, `open` writes no stamp. The field is optional, within `CURRENT_VERSION` (OP-8).
- **Followed live through the daemon's project cache.** The reach keeps `projectId` on every thread and the shell's projects, and gives them in `T3Facts`. The daemon also keeps a project cache in its state dir. For each project id it holds the last title and icon it saw, and the icon's bytes by T3's content hash. Every `ProjectUpdated` updates it, so a rename in T3 reaches every effort of that Project, finished ones included. The cache is not a Record. No new Record writer is added and no journal gains lines.
- **Which name shows.** Live first, then the cache, then the stamp, then the Repo name. The lookup uses the stamped id. Main's current thread is used only when there is no stamp. The T3 thread title is never a name.
- **Repo name.** A pure compiler rule takes the repo's path and strips known worktree layouts: `<repo>/.claude/worktrees/<x>` → `<repo>`, and `~/.t3/worktrees/<repo>/<x>` → `<repo>`. Any other path gives its basename. Legacy efforts (ADR 0032), and efforts with no stamp while T3 and the cache know nothing, are named this way. No effort is opened outside T3 (ADR 0027; `open` refuses without `T3CODE_THREAD_ID`), so that source gets no rule.
- **Icons.**
  - An explicit Lucide, emoji or monogram icon travels as data in the model.
  - An image icon is resolved by T3. The daemon calls `assets.createUrl` (a new wire root, regenerated per RCH-2) with the Project's `workspaceRoot`, then GETs T3's `/api/assets/…`. It caches the bytes by hash. The Board so shows exactly the icon T3 shows, with no second copy of T3's rules for finding it.
  - Without an icon, or when an image fails to load, the compiler gives T3's own derived monogram (the same letters and the same colour name), so the badge matches T3's sidebar.
- **The icon route.** `GET /api/projects/:project/icon/:hash` is one entry in `ROUTES` (API-1). The page fetches it through its signed client (VW-3) and shows it as a `blob:` URL, kept in memory by hash. That is one request per Project per session, with no media ticket. The response keeps ADR 0012's headers (exact `Content-Type`, `nosniff`, the sandbox CSP, `CORP same-origin`). It is immutable, because the hash names the bytes. It takes ADR 0012's image types plus `.ico`. T3 already serves `.icns` as PNG.
- **One name everywhere.** One compiled effort name replaces `basename` in every view, `agent-flow show`, the Settled shelf, the effort header and pushes (CHIP-10). The name is the Project's name or the Repo name, with the `open` title.
  - With the daemon down, `agent-flow show` uses the stamp, then the Repo name.

## Considered options

- **Live only**, with no stamp: the name was lost when T3 deleted the thread. **Stamping id and title, with no follow-up**: the stamp went stale on a rename.
- **The daemon appends a `project` line on each rename**: the rename would have been kept as history, at the cost of the daemon writing Records for the first time. Rejected for the cache. The consequence is that a Finished effort's replay shows its Project's current name, not the name it had then.
- **The daemon reads the icon file itself**, or **the model embeds the icon**: rejected. The first copies T3's discovery rules. The second sends icons of any size on every model update, and the CSP has no `data:`.
- **A per-effort icon route on ADR 0012's media ticket**: rejected. Efforts share a Project, and a per-render ticket defeats caching.

## Consequences

- Ticket 04 sets the page-side pattern rule for drawing a Project's icon image.
- Ticket 03 sets the look, including how T3's colour names map onto Board tokens.

## Amendment, 2026-12-17: T3's scratch "No project" Project names no effort (ticket 39)

An effort opened from a T3 scratch thread was stamped with T3's scratch Project, titled "No project". After T3's "Turn into project" moved main's thread to a real Project, the effort still read "No project", because the lookup used the stamped id. Two rules now hold, at Bernardo's request.

- **T3's rule tells the scratch Project apart, never its title.** T3 0.1.16 marks a Project as scratch when its `workspaceRoot` resolves to `ServerConfig.scratchWorkspaceRoot` (`ManagedProjectFolders.isScratchRoot`). The reach reads that root from the `subscribeServerConfig` stream it already follows for the Machine kind (ADR 0050). It marks the Project `scratch` in `T3Facts`, an optional field within the current protocol (OP-8). The project cache keeps the mark. A T3 that names no scratch root marks no Project.
- **A stamp on the scratch Project counts as no stamp.** Main's current thread's Project names the effort: live, then the cache, then the Repo name, as above. Main's thread on the scratch Project names none. This holds in every view and in `agent-flow show`. With the daemon down, `show` reads only the cache's scratch marks, so a scratch stamp gives the Repo name, never "No project". An existing effort follows its Project once released, without being reopened, and its Records are not rewritten.
- **`open` writes no stamp** when main's thread is on the scratch Project.
