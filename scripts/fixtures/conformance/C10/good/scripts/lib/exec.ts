// Runs a program with an argv, never through a shell (EXE-1, SCR-4).
export interface Call {
  program: string;
  args: readonly string[];
}
export const ssh: Call = { program: "ssh", args: ["mac", "agent-flow", "release"] };
