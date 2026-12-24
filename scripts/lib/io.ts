// The one door between a script and the world (SCR-1, SCR-2, SCR-3; ADR 0040).
//
// A script exports `main(argv, io)` and ends with
// `if (import.meta.main) await runMain("<name>", main);`. It reads the
// environment and the working directory, and writes its lines, only through
// `io`. Tests call `main` in-process with `testIo()` (SCR-5).

/** What a script may touch of its process: env, cwd, and one line at a time out and err. */
export interface Io {
  readonly env: Readonly<Record<string, string | undefined>>;
  readonly cwd: string;
  /** Writes one line to stdout. */
  out(line: string): void;
  /** Writes one line to stderr. */
  err(line: string): void;
}

/** A script's entry point: argv without the program and script, exit 0 pass, 1 failure, 2 usage. */
export type Main = (argv: string[], io: Io) => Promise<number>;

/** An Io that keeps every line, for tests. */
export interface TestIo extends Io {
  readonly stdout: string[];
  readonly stderr: string[];
}

export function testIo(
  given: { env?: Record<string, string | undefined>; cwd?: string } = {},
): TestIo {
  const stdout: string[] = [];
  const stderr: string[] = [];
  return {
    env: { ...(given.env ?? {}) },
    cwd: given.cwd ?? process.cwd(),
    stdout,
    stderr,
    out: (line) => {
      stdout.push(line);
    },
    err: (line) => {
      stderr.push(line);
    },
  };
}

function processIo(): Io {
  return {
    env: process.env,
    cwd: process.cwd(),
    out: (line) => {
      process.stdout.write(`${line}\n`);
    },
    err: (line) => {
      process.stderr.write(`${line}\n`);
    },
  };
}

/**
 * Runs `main` with the process's argv and Io and sets the exit code to its
 * result. An unexpected throw prints `<name>: internal error: <message>` and
 * exits 1 (SCR-2).
 */
export async function runMain(name: string, main: Main): Promise<void> {
  const io = processIo();
  let code: number;
  try {
    code = await main(process.argv.slice(2), io);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    io.err(`${name}: internal error: ${firstLine(message)}`);
    code = 1;
  }
  process.exitCode = code;
}

/** The text's first line, without trailing space: every failure is one line. */
export function firstLine(text: string): string {
  return (text.split("\n", 1)[0] ?? "").trimEnd();
}
