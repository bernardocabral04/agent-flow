// A sample of T3's packages/contracts/src/orchestrationV2.ts for t3-wire's
// tests: the exports scripts/t3-wire.ts reads, small, with one case for each
// post-pass rule.
import * as Schema from "effect/Schema";

export const ThreadId = Schema.String.check(Schema.isMinLength(1));

export const OrchestrationV2ShellThreadStatus = Schema.Literals(["idle", "running", "failed"]);

// Not exported, and used twice: one definition, named by its first use.
const Cursor = Schema.Struct({ sequence: Schema.Int, at: Schema.String });

export const OrchestrationV2ThreadShellNativeMetadata = Schema.Struct({
  cursorStoreCwd: Schema.NullOr(Schema.String),
});

export const OrchestrationV2ThreadShell = Schema.Struct({
  id: ThreadId,
  status: OrchestrationV2ShellThreadStatus,
  lastErrorCode: Schema.NullOr(Schema.String),
  // A nullable union of objects: the post-pass hoists `null`.
  startedBy: Schema.NullOr(
    Schema.Union([
      Schema.Struct({ kind: Schema.Literal("user") }),
      Schema.Struct({ kind: Schema.Literal("agent"), threadId: ThreadId }),
    ]),
  ),
  // Inline, named by typify as its parent and property, which is an export's name too.
  nativeMetadata: Schema.Struct({ title: Schema.String }),
  stored: OrchestrationV2ThreadShellNativeMetadata,
  cursor: Cursor,
});

export const OrchestrationV2ShellStreamItemBase = Schema.Union([
  Schema.Struct({
    kind: Schema.Literal("snapshot"),
    threads: Schema.Array(OrchestrationV2ThreadShell),
  }),
  Schema.Struct({
    kind: Schema.Literal("thread.updated"),
    thread: OrchestrationV2ThreadShell,
  }),
  Schema.Struct({ kind: Schema.Literal("thread.removed"), threadId: ThreadId }),
]);

export const OrchestrationV2SubscribeShellInput = Schema.Struct({
  afterSequence: Schema.optionalKey(Schema.Int),
  compactShell: Schema.optionalKey(Schema.Boolean),
});

export const OrchestrationV2SubscribeThreadInput = Schema.Struct({ threadId: ThreadId });

export const OrchestrationV2ThreadProjection = Schema.Struct({
  thread: OrchestrationV2ThreadShell,
  cursor: Cursor,
});

// Like `withRecordIdTable`: the plain union, decoded from another wire.
export const OrchestrationV2ThreadStreamItem = Schema.fromJsonString(
  Schema.Union([
    Schema.Struct({ kind: Schema.Literal("synchronized") }),
    Schema.Struct({
      kind: Schema.Literal("snapshot"),
      projection: OrchestrationV2ThreadProjection,
    }),
  ]),
);

export const OrchestrationV2ThreadLaunchInput = Schema.Struct({
  commandId: Schema.String,
  threadId: Schema.optional(ThreadId),
  title: Schema.String.check(Schema.isMaxLength(80)),
  initialMessage: Schema.optional(Schema.Struct({ text: Schema.String })),
});

export const OrchestrationV2ThreadLaunchResult = Schema.Struct({
  threadId: ThreadId,
  projection: OrchestrationV2ThreadProjection,
});

export const OrchestrationV2Command = Schema.Union([
  Schema.Struct({
    type: Schema.Literal("message.dispatch"),
    commandId: Schema.String,
    threadId: ThreadId,
    text: Schema.String,
  }),
  Schema.Struct({
    type: Schema.Literal("thread.archive"),
    commandId: Schema.String,
    threadId: ThreadId,
  }),
]);

export const OrchestrationV2DispatchCommandResult = Schema.Struct({ sequence: Schema.Int });

export const OrchestrationV2GetThreadProjectionInput = Schema.Struct({ threadId: ThreadId });

export class OrchestrationV2GetShellSnapshotError extends Schema.TaggedError<OrchestrationV2GetShellSnapshotError>()(
  "OrchestrationV2GetShellSnapshotError",
  { message: Schema.String },
) {}

export class OrchestrationV2GetThreadProjectionError extends Schema.TaggedError<OrchestrationV2GetThreadProjectionError>()(
  "OrchestrationV2GetThreadProjectionError",
  { threadId: ThreadId, message: Schema.String },
) {}

export class OrchestrationV2ThreadLaunchError extends Schema.TaggedError<OrchestrationV2ThreadLaunchError>()(
  "OrchestrationV2ThreadLaunchError",
  { message: Schema.String },
) {}

export class OrchestrationV2DispatchCommandError extends Schema.TaggedError<OrchestrationV2DispatchCommandError>()(
  "OrchestrationV2DispatchCommandError",
  { commandId: Schema.String, message: Schema.String },
) {}
