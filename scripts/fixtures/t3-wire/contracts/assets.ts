// A sample of T3's packages/contracts/src/assets.ts for t3-wire's tests.
import * as Schema from "effect/Schema";

export const AssetResource = Schema.Union([
  Schema.TaggedStruct("workspace-file", { threadId: Schema.String, path: Schema.String }),
  Schema.TaggedStruct("project-favicon", {
    cwd: Schema.String,
    path: Schema.optional(Schema.String),
  }),
]);

export const AssetCreateUrlInput = Schema.Struct({ resource: AssetResource });

export const AssetCreateUrlResult = Schema.Struct({
  relativeUrl: Schema.String.check(Schema.isMaxLength(4096)),
  expiresAt: Schema.Number,
  fileRevision: Schema.optional(Schema.String),
});

export class AssetNotFoundError extends Schema.TaggedError<AssetNotFoundError>()(
  "AssetNotFoundError",
  { message: Schema.String },
) {}

export class AssetForbiddenError extends Schema.TaggedError<AssetForbiddenError>()(
  "AssetForbiddenError",
  { message: Schema.String },
) {}

export const AssetAccessError = Schema.Union([AssetNotFoundError, AssetForbiddenError]);
