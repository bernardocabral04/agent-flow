// A sample of T3's packages/contracts/src/auth.ts for t3-wire's tests.
import * as Schema from "effect/Schema";

export class EnvironmentAuthorizationError extends Schema.TaggedError<EnvironmentAuthorizationError>()(
  "EnvironmentAuthorizationError",
  { requiredScope: Schema.String },
) {}
