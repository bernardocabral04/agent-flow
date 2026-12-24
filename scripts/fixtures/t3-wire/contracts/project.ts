// A sample of T3's packages/contracts/src/project.ts for t3-wire's tests.
import * as Schema from "effect/Schema";

export const Project = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  workspaceRoot: Schema.String,
  deletedAt: Schema.NullOr(Schema.String),
});

export const ProjectMutation = Schema.Union([
  Schema.Struct({
    type: Schema.Literal("project.create"),
    commandId: Schema.String,
    projectId: Schema.String,
    title: Schema.String,
    workspaceRoot: Schema.String,
  }),
  Schema.Struct({
    type: Schema.Literal("project.delete"),
    commandId: Schema.String,
    projectId: Schema.String,
    force: Schema.optional(Schema.Boolean),
  }),
]);

export class ProjectMutationError extends Schema.TaggedError<ProjectMutationError>()(
  "ProjectMutationError",
  { commandId: Schema.String, message: Schema.String },
) {}
