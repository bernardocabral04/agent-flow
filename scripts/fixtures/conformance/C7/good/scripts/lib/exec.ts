export interface Call {
  program: string;
  args: readonly string[];
  timeoutMs: number;
  env: Readonly<Record<string, string | undefined>>;
}

export type Outcome = { ok: true; stdout: string } | { ok: false; line: string };

export async function run(call: Call): Promise<Outcome> {
  const child = Bun.spawn([call.program, ...call.args], { stdin: "ignore", env: { ...call.env } });
  const timer = setTimeout(() => child.kill(), call.timeoutMs);
  const stdout = await new Response(child.stdout).text();
  const code = await child.exited;
  clearTimeout(timer);
  return code === 0 ? { ok: true, stdout } : { ok: false, line: `${call.program}: exited ${code}` };
}
