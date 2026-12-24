# T3 0.1.15 frames

Real WebSocket frames of T3 Code 0.1.15, recorded on this box by
`scripts/t3-record.ts` for the fake T3 (RCH-7). Every file but the ones listed
under **Synthetic** is a recording. None is edited by hand: to refresh them,
rerun the recorder into this folder. The address below and the `url` in
`manifest.json` are examples: the recorder never writes the one it dialled.

```
bun scripts/t3-record.ts --url ws://100.64.0.7:3773/ws \
  --instance claude-personal --model claude-haiku-5-5 \
  --work "$CLAUDE_JOB_DIR/tmp/t3-record" --out crates/t3/fixtures/t3-0.1.15
```

The recorder overwrites the scene files and `manifest.json`. It leaves this
README and the synthetic files alone.

## Format

One JSONL file per scene. Each line is one frame:
`{"dir":"out"|"in","frame":<Effect RPC JSON frame>}`. `out` is the client,
`in` is T3. The socket is `ws://<host>:3773/ws?orchestrationProtocol=2`,
opened with `Authorization: Bearer <token>`. The token is never recorded.

- Requests are `{"_tag":"Request","id","tag","payload","headers":[]}`. T3
  answers with `Chunk {requestId, values}` for a stream and
  `Exit {requestId, exit: Success {value} | Failure {cause}}`.
- **Not recorded:** the client's `{"_tag":"Ack","requestId"}`, sent after
  every chunk (T3 holds a stream's next chunk until it gets one), and T3's
  `{"_tag":"Pong"}` heartbeat, every 20 s. A fake T3 must expect the Acks.
- The shell is filtered to the throwaway project. Other projects' threads,
  projects and repository roots are cut from each chunk. A chunk left empty
  is dropped.
- Paths, ids and times are real. The throwaway repo was
  `/home/bernardo/.claude/jobs/9f998988/tmp/t3-record/repo`.

### Request ids are shared across the run

The scenes are one run over one socket, cut into files. Request ids count up
across the whole run, and a stream opened in one scene keeps sending chunks in
later ones:

- the shell stream is request `1` (opened in `shell-subscribe.jsonl`), and its
  chunks appear in almost every scene;
- the main thread's stream is request `4` (opened in
  `thread-subscribe.jsonl`), and its chunks appear in the dispatch,
  permission-prompt and archive scenes, until `cleanup.jsonl` interrupts it.

So a scene does not replay alone. A fake T3 must map the ids: answer the
client's own request ids, and send a scene's stream chunks on whatever ids the
client used to open the shell and thread streams.

`manifest.json` names the run: the T3 version, provider instance and model,
the project id, the thread id of each scene, and the consent results below.

## Scenes

| File | What it shows |
|---|---|
| `shell-subscribe.jsonl` | `orchestration.subscribeShell` with `requestCompletionMarker`: snapshot, `synchronized`, then a second snapshot with the projects |
| `project-create.jsonl` | `projects.mutate` `project.create` for the throwaway repo |
| `launch-thread.jsonl` | `orchestration.launchThread` with `creationSource: "server"`: a new thread and its first message in one call |
| `thread-subscribe.jsonl` | `orchestration.subscribeThread` on that thread: snapshot, then events until the first turn completes |
| `dispatch.jsonl` | `orchestration.dispatchCommand` `message.dispatch` as (`user`, `web`), until the turn completes |
| `dispatch-server.jsonl` | The same, as (`user`, `server`) |
| `dispatch-agent-mcp.jsonl` | The same, sent as (`agent`, `mcp`) |
| `projection.jsonl` | One `orchestration.getThreadProjection`, with every message's stored `createdBy` and `creationSource` |
| `rpc-error.jsonl` | `getThreadProjection` of an unknown thread: an `Exit` `Failure` with `OrchestrationV2GetThreadProjectionError` |
| `permission-prompt.jsonl` | `approval-required` thread asked to run `mkdir`: `running` with `pendingRuntimeRequest` kind `command`, then a projection read |
| `waiting-background.jsonl` | A turn that ends with `sleep 40` in the background: `completed` with an awaited `pendingBackgroundTasks` entry. T3's own thread list calls this `waiting` |
| `failed-api-error.jsonl` | A model id the provider lacks: `failed`, `lastErrorClass` `provider_error`, `lastErrorCode` `api_error_400` |
| `failed-workspace-missing.jsonl` | An `existing_worktree` that is not there: `failed`, `provider_error`, `t3_workspace_missing` |
| `cancelled-queued.jsonl` | A message queued (`queue_after_active`) behind a running turn, `thread.stop` (which holds the queue), then `queued-run.cancel`: the thread's status is `cancelled` |
| `interrupted-stop.jsonl` | `thread.stop` on the permission thread: `interrupted` |
| `archive.jsonl` | `thread.archive`: `thread.removed` from `active` |
| `cleanup.jsonl` | Thread stream `Interrupt`, then archive and delete of every thread, then `project.delete`. A thread still holding work is stopped first: `thread.stop` clears its `pendingBackgroundTasks` |

**Telling an API error apart.** `lastErrorClass` alone does not: an API error
and a missing workspace are both `provider_error`. `lastErrorCode` does. The
Claude adapter sets it to `api_error_<HTTP status>` for an API error (a 429
becomes class `usage_limit`). Other failures carry their own code.

## Consent: which messages reach the model unprefixed

T3 puts a note such as `[T3 Code: this message came through T3 Code's tools,
not from the user typing in this chat.]` before a message only when T3 stores
it as `createdBy: "agent"` (with a sender thread, a linked sender, or
`creationSource: "mcp"`) or with a `scheduledTaskId`
(`withMessageSenderNote` in T3's `packages/contracts/src/orchestrationV2.ts`).
Over the WebSocket, T3 stores every `message.dispatch` and every launch's first
message as `createdBy: "user"`, whatever the client sends, and keeps the
client's `creationSource`.

Recorded on the real T3 (the Claude transcript of the throwaway repo):

| Call | Sent (createdBy, creationSource) | Stored by T3 | Reached the model |
|---|---|---|---|
| `launchThread` first message | (none, `server`) | (`user`, `server`) | verbatim |
| `dispatchCommand` | (`user`, `web`) | (`user`, `web`) | verbatim |
| `dispatchCommand` | (`user`, `server`) | (`user`, `server`) | verbatim |
| `dispatchCommand` | (`agent`, `mcp`) | (`user`, `mcp`) | verbatim: T3 overrode `agent` |

**The daemon's pair is (`user`, `server`).** It reaches the model unprefixed,
on launch and on dispatch. No socket client can get the agent note: T3 drops
the `agent` it is sent. Only a `scheduledTaskId` on a dispatch would add a
note; the recorder does not send one, and the daemon must not either.

## Synthetic

Hand-built, because 0.1.15 did not produce them here. Each one starts from a
recorded row and changes only the fields named below; the two `assets.createUrl`
scenes and the two server config scenes start from T3 0.1.15's contract and server
code instead, as their rows say. Each one was decoded with the generated types
(`crates/t3/src/wire/generated.rs`, in a throwaway crate) before it was committed,
save the server config scenes: `subscribeServerConfig` has no generated entry
(`scripts/t3-wire.ts`, `LEAVES`), so they hold only what the reach reads raw,
each Machine kind decoded with the generated `EnvironmentMachineKind`.

| File | Built from | Changed | Why |
|---|---|---|---|
| `synthetic-waiting-status.jsonl` | The last `thread.updated` of `waiting-background.jsonl` | `status` and `activityRunStatus` `waiting`, `activeRunId` null | The shell's literal `waiting` run status is a legacy state. A turn that leaves background work ends `completed`. T3's own reader (`detailActiveRunId` in `OrchestratorMcpService.ts`) still handles `status: "waiting"` with a null `activeRunId`, so a client must too. |
| `synthetic-failed-usage-limit.jsonl` | The `failed` row of `failed-api-error.jsonl` | `lastErrorClass` `usage_limit`, `lastErrorCode` `api_error_429`, `lastError` T3's rate-limit text | A rate limit cannot be provoked on purpose. Class, code and text are the Claude adapter's for a 429 (`providerFailureFromResult`). `usageLimitResetAt` stays null, as on a session with no reset time. |
| `synthetic-failed-unknown.jsonl` | The `failed` row of `failed-api-error.jsonl` | `lastErrorClass` `unknown`, `lastErrorCode` null, `lastError` an invented line | A failure T3 cannot classify (Seam 1's UNKNOWN row). No way found to provoke one; the text is not T3's. |
| `synthetic-queued-status.jsonl` | The `starting` row of `dispatch.jsonl` | `status` `queued`; `activityRunStatus`, `activeRunId`, `activityRunStartedAt` and `latestRunStartedAt` null (the activity status has no `queued`) | The recordings here show no `queued` row. Seam 1's `queued` row of the Liveness table (ticket 51). |
| `synthetic-preparing-status.jsonl` | The `starting` row of `dispatch.jsonl` | `status` and `activityRunStatus` `preparing`, `activityRunStartedAt` and `latestRunStartedAt` null | The recordings here show no `preparing` row. Seam 1's `preparing` row (ticket 51). |
| `synthetic-idle-status.jsonl` | The last `thread.updated` of `dispatch.jsonl` | `status` `idle`, `activityRunStatus` null | The recordings here show no literal `idle` row: a recorded turn ends `completed`. Seam 1's literal `idle` row (ticket 51). |
| `synthetic-assistant-reply.jsonl` | The last `thread.updated` of `dispatch.jsonl` | `latestVisibleMessage` the model's (`role` `assistant`), its text `READY Lane-01`, its `updatedAt` the row's | The recorder keeps no message text, so every recorded row has a null `latestVisibleMessage`. Seam 1's owed reply (`AWAITING-MAIN`) and the ladder's reply word read the first word of the model's last message (ticket 54); a case changes the text. |
| `synthetic-projects.jsonl` | The `project.updated` of `launch-thread.jsonl` | Five items, one Chunk each on the shell's request, each `project` the recorded row with its own `id`, `title`, `workspaceRoot` (under `/srv/t3-fixture/`), `hasCustomTitle` true and `projectIcon`: Atlas and Plain none, Lighthouse a Lucide `rocket` in `violet`, Greenhouse the emoji 🌱, Mill Works a monogram `MW` in `teal` | The recorder makes one bare project. The Project marks (ticket 15; ADR 0043, 0045) need T3's kinds of explicit icon side by side. Atlas and Plain differ only in what `assets.createUrl` answers for them (an image T3 finds in the root, or none): T3 puts no explicit icon on such a row. The Seam 1 and Seam 2 fakes both serve these five. |
| `synthetic-asset-url.jsonl` | T3 0.1.15's `assets.createUrl` contract (`packages/contracts/src/assets.ts`, `AssetCreateUrlResult`) and its answer for a `project-favicon` (`apps/server/src/assets/AssetAccess.ts`) | One request on the resource `project-favicon` with Atlas's root, and its `Exit`: `relativeUrl` `/api/assets/<token>/v<hash>-favicon.png` (in T3 the hash is the bytes' sha256 hex; here 64 invented hex digits), `expiresAt` a time in ms; the token is an invented one | The recorder opens no `assets.createUrl`, and its throwaway project has no icon. The daemon asks it for every Project without an explicit icon (ticket 25; ADR 0043). The fakes answer from this template, the file name and token replaced per Project. |
| `synthetic-asset-missing.jsonl` | As `synthetic-asset-url.jsonl` | One request with Plain's root, and its `Exit`: `relativeUrl`'s file name T3's missing marker, `project-favicon-missing` (`packages/shared/src/projectFavicon.ts`) | T3's answer when it finds no icon in a Project's root: the daemon reads it as "no icon". |
| `synthetic-server-config.jsonl` | T3 0.1.15's `subscribeServerConfig` contract (`packages/contracts/src/rpc.ts`, `WsSubscribeServerConfigRpc`; `server.ts`, `ServerConfigStreamSnapshotEvent`) | One `subscribeServerConfig` request with an empty payload, and its first chunk: a `snapshot` whose `config` holds only what the reach reads, the Environment's descriptor (`environment`, its `platform` with no `machine`) and two of its `settings` (`environmentIcon` null, `environmentName` empty). A real snapshot holds T3's whole `ServerConfig` | The recorder opens no `subscribeServerConfig`, which T3 authorises on `orchestration:read` alone (`apps/server/src/auth/RpcAuthorization.ts`). The daemon reads the Machine kind from it (ticket 27; ADR 0050), raw, as T3 resolves it (`resolveEnvironmentMachineKind`): `settings.environmentIcon`, else `environment.platform.machine`, else `server`. The fakes answer from this template, the two values set as a scene asks (a Settings icon, a platform machine, neither). |
| `synthetic-settings-updated.jsonl` | As `synthetic-server-config.jsonl`, `ServerConfigStreamSettingsUpdatedEvent` | One chunk on that request: a `settingsUpdated` whose `payload.settings` holds `environmentIcon` `mac-mini` and `environmentName` empty, of T3's whole `ServerSettings` | What T3 pushes when its Settings change, the Icon among them: the daemon follows the Machine kind on it. The fakes push it, the icon set as a scene asks. |
