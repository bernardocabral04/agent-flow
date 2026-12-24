// A sample of T3's packages/contracts/src/environment.ts for t3-wire's tests.
import * as Schema from "effect/Schema";

export const ENVIRONMENT_MACHINE_KINDS = [
  "server",
  "cloud",
  "linux",
  "desktop",
  "laptop",
  "mac-mini",
  "mac-studio",
] as const;
export const EnvironmentMachineKind = Schema.Literals(ENVIRONMENT_MACHINE_KINDS);

export const ExecutionEnvironmentPlatform = Schema.Struct({
  os: Schema.String,
  machine: Schema.optional(EnvironmentMachineKind),
});
