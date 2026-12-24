// T3 record: proves T3's WebSocket RPC on this box and records its frames for
// the fake T3 (RCH-3, RCH-7; ADR 0030, 0038, 0040).
//
// Usage: bun scripts/t3-record.ts --url <T3 ws url> --instance <provider instance>
//          --model <model> --work <new dir> --out <crates/t3/fixtures/t3-<version>>
//          [--timeout <seconds per wait, default 180>]   (alias: bun run t3:record)
//        e.g. --url ws://100.64.0.7:3773/ws --instance claude-personal
//             --model claude-haiku-5-5 --work $CLAUDE_JOB_DIR/tmp/t3-record
//             --out crates/t3/fixtures/t3-0.1.15
// Runs   t3 (version, `auth session issue`, `auth session revoke`, `auth session
//        list`) and git (a throwaway repo in <work>/repo, with no user or system
//        git config), both on PATH.
// Reads  the Claude transcript of the throwaway repo under $HOME/.claude/projects,
//        to prove what reached the model (--instance must be a Claude one).
// Writes <work>/repo, <work>/scenes, and under --out one JSONL file per scene,
//        each line `{"dir":"out"|"in","frame":<frame>}`, plus manifest.json,
//        copied there only after a clean run. Other files in --out (README.md,
//        the synthetic states) are left alone. It removes the throwaway repo's
//        Claude transcripts at the end, and refuses to start if they exist.
//
// It works in a throwaway repo, on a token carrying only orchestration:read and
// orchestration:operate, held in memory only. Over one socket it subscribes to
// the shell, creates the repo's T3 project (projects.mutate) and a thread with
// its first message in one launchThread, subscribes to the thread, dispatches
// to it, reads it once (getThreadProjection), reads an unknown thread (an RPC
// error), provokes a permission prompt, background work after a finished turn,
// an API-error `failed` (a model id the provider lacks), a non-API `failed` (a
// missing worktree), `cancelled` (a queued run cancelled) and `interrupted`
// (thread.stop), and archives.
//
// The consent proof (ADR 0030): the launch's first message and each dispatched
// message must reach the model exactly as sent, with no "not from the user"
// note before it. It sends four (createdBy, creationSource) pairs: the launch
// as (user, server), dispatches as (user, web), (user, server) and (agent,
// mcp). A changed message of the first three stops the proof; the fourth is
// only recorded. The manifest's `consent` holds each pair as sent, as T3
// stored it, and as it reached the model.
//
// Whatever happens, and on SIGINT or SIGTERM too, it then stops, archives and
// deletes every thread it launched and deletes every project it created,
// whether or not the shell showed them, revokes the token, and says what it
// could not remove.
//
// The recording keeps every frame of a scene but the heartbeats (incoming
// `Pong`) and the client's stream `Ack`s, and keeps only the throwaway
// project's rows of the shell: another project's threads never reach a file.
// The token is sent only in the socket's Authorization header; it is never
// printed, written or recorded. The manifest's `url` names an example host,
// never the one dialled.
//
// Serves SCR-1, SCR-2, SCR-4.

import {
  appendFileSync,
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { basename, join } from "node:path";
import { type Outcome, run } from "./lib/exec.ts";
import { firstLine, type Io, runMain } from "./lib/io.ts";

const NAME = "t3-record";
const USAGE = `${NAME}: usage: bun scripts/t3-record.ts --url <ws url> --instance <id> --model <id> --work <new dir> --out <dir> [--timeout <s>]`;
const PROGRAM_TIMEOUT_MS = 60_000;
/** The orchestration protocol T3 0.1.15 speaks (contracts' ORCHESTRATION_PROTOCOL_VERSION). */
export const ORCHESTRATION_PROTOCOL = 2;
export const SCOPES = ["orchestration:read", "orchestration:operate"] as const;
/** A model id no provider has: its run fails on an API error. */
export const NO_SUCH_MODEL = "agent-flow-no-such-model";
/** How long the WebSocket handshake may take (or --timeout, if shorter). */
const OPEN_TIMEOUT_MS = 10_000;
/**
 * How long the shell scene goes on after `synchronized`: T3 sends a second
 * snapshot, with the projects, right after it.
 */
const SETTLE_MS = 1_500;
/**
 * How long cleanup waits for T3 to show a stop or a project delete; past it, a
 * stopped thread is deleted anyway, and a project still listed is left behind.
 */
const STOP_WAIT_MS = 15_000;
/** git with no user or system config: nothing prompts, signs or hooks in. */
const GIT_ENV = {
  GIT_CONFIG_GLOBAL: "/dev/null",
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_TERMINAL_PROMPT: "0",
};

/** The scenes, in the order they run: each is one file under --out. */
export const SCENES = [
  "shell-subscribe",
  "project-create",
  "launch-thread",
  "thread-subscribe",
  "dispatch",
  "dispatch-server",
  "dispatch-agent-mcp",
  "projection",
  "rpc-error",
  "permission-prompt",
  "waiting-background",
  "failed-api-error",
  "failed-workspace-missing",
  "cancelled-queued",
  "interrupted-stop",
  "archive",
  "cleanup",
] as const;
type SceneName = (typeof SCENES)[number];

type Json = null | boolean | number | string | Json[] | JsonObject;
type JsonObject = { [key: string]: Json };

class Refusal extends Error {}

/** The error as a Refusal; anything else is a bug and goes on up. */
function refusal(error: unknown): Refusal {
  if (error instanceof Refusal) return error;
  throw error;
}

interface Options {
  url: string;
  instance: string;
  model: string;
  work: string;
  out: string;
  /** <work>/scenes: the scenes are recorded here, and copied to `out` only when all went well. */
  staging: string;
  timeoutMs: number;
  home: string;
}

/** The host the manifest names instead of the one dialled, which may be a private address. */
const EXAMPLE_HOST = "100.64.0.7";

function exampleUrl(dialled: string): string {
  const url = new URL(dialled);
  return `${url.protocol}//${EXAMPLE_HOST}${url.port === "" ? "" : `:${url.port}`}${url.pathname}`;
}

/** Ends the proof early: a signal, seen at the next step or wait. */
class Halt {
  reason: string | null = null;
  private readonly listeners = new Set<(reason: string) => void>();

  stop(reason: string): void {
    if (this.reason !== null) return;
    this.reason = reason;
    for (const listener of this.listeners) listener(reason);
  }

  /** Calls `listener` once halted (at once if already); returns its removal. */
  on(listener: (reason: string) => void): () => void {
    if (this.reason !== null) {
      listener(this.reason);
      return () => undefined;
    }
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  check(): void {
    if (this.reason !== null) throw new Refusal(this.reason);
  }

  /** `promise`, unless the halt comes first. */
  async race<T>(promise: Promise<T>): Promise<T> {
    let off: () => void = () => undefined;
    const halted = new Promise<never>((_, reject) => {
      off = this.on((reason) => reject(new Refusal(reason)));
    });
    try {
      return await Promise.race([promise, halted]);
    } finally {
      off();
    }
  }
}

export async function main(argv: string[], io: Io): Promise<number> {
  const options = parse(argv, io);
  if (options === null) {
    io.err(USAGE);
    return 2;
  }
  if (options.home === "") {
    io.err(`${NAME}: HOME is not set (the proof reads Claude's transcripts under it)`);
    return 2;
  }
  const say = (line: string) => io.out(line);
  const halt = new Halt();
  const onInt = () => halt.stop("interrupted by SIGINT");
  const onTerm = () => halt.stop("interrupted by SIGTERM");
  process.on("SIGINT", onInt);
  process.on("SIGTERM", onTerm);
  let session: Session | undefined;
  let socket: Socket | undefined;
  let repo: string | undefined;
  const failures: string[] = [];
  try {
    const version = await t3Version(io);
    if (basename(options.out) !== `t3-${version}`) {
      throw new Refusal(`T3 is v${version}, but --out is ${basename(options.out)}`);
    }
    say(`t3 v${version} at ${options.url}`);
    halt.check();
    repo = await throwawayRepo(io, options);
    halt.check();
    session = await issue(io);
    checkScopes(session);
    say(`token: session ${session.id} with ${SCOPES.join(", ")} (in memory only)`);
    halt.check();
    socket = await halt.race(Socket.open(options, session.token, repo));
    const opened = socket;
    halt.on((reason) => opened.haltProof(reason));
    const proof = new Proof(opened, options, repo, version, say);
    const running = proof.run();
    running.catch(() => undefined);
    await halt.race(running);
  } catch (error) {
    failures.push(refusal(error).message);
  } finally {
    try {
      if (socket !== undefined) failures.push(...(await cleanUp(socket, say)));
    } finally {
      if (session !== undefined) failures.push(...(await revoke(io, session, say)));
      if (repo !== undefined) forgetTranscript(options.home, repo, say);
      process.off("SIGINT", onInt);
      process.off("SIGTERM", onTerm);
    }
  }
  if (failures.length > 0) {
    io.err(`${NAME}: ${failures.join("; ")}`);
    return 1;
  }
  mkdirSync(options.out, { recursive: true });
  for (const file of [...SCENES.map((scene) => `${scene}.jsonl`), "manifest.json"]) {
    copyFileSync(join(options.staging, file), join(options.out, file));
  }
  say(`wrote ${SCENES.length} scenes and manifest.json to ${options.out}`);
  return 0;
}

function parse(argv: string[], io: Io): Options | null {
  const given = new Map<string, string>();
  for (let i = 0; i < argv.length; i += 2) {
    const key = argv[i];
    const value = argv[i + 1];
    if (key === undefined || value === undefined || !key.startsWith("--")) return null;
    if (given.has(key)) return null;
    given.set(key, value);
  }
  const known = ["--url", "--instance", "--model", "--work", "--out", "--timeout"];
  if ([...given.keys()].some((key) => !known.includes(key))) return null;
  const url = given.get("--url");
  const instance = given.get("--instance");
  const model = given.get("--model");
  const work = given.get("--work");
  const out = given.get("--out");
  const timeout = Number(given.get("--timeout") ?? "180");
  if (!url || !instance || !model || !work || !out) return null;
  if (!/^wss?:\/\//.test(url) || !Number.isInteger(timeout) || timeout <= 0) return null;
  const absolute = (path: string) => (path.startsWith("/") ? path : join(io.cwd, path));
  return {
    url,
    instance,
    model,
    work: absolute(work),
    out: absolute(out),
    staging: join(absolute(work), "scenes"),
    timeoutMs: timeout * 1000,
    home: io.env.HOME ?? "",
  };
}

// --- The programs ----------------------------------------------------------

function ok(outcome: Outcome): string {
  if (!outcome.ok) throw new Refusal(outcome.line);
  return outcome.stdout;
}

async function t3(io: Io, args: string[]): Promise<string> {
  return ok(await run({ program: "t3", args, timeoutMs: PROGRAM_TIMEOUT_MS, env: io.env }));
}

async function t3Version(io: Io): Promise<string> {
  const line = (await t3(io, ["--version"])).trim();
  const version = /^t3 v(\d+\.\d+\.\d+)$/.exec(line)?.[1];
  if (version === undefined) throw new Refusal(`t3 --version printed no version`);
  return version;
}

async function throwawayRepo(io: Io, options: Options): Promise<string> {
  const work = options.work;
  if (existsSync(work) && readdirSync(work).length > 0) {
    throw new Refusal(`--work ${work} is not empty`);
  }
  const repo = join(work, "repo");
  // The proof removes the repo's Claude transcripts at the end: only its own.
  const transcripts = transcriptFolder(options.home, repo);
  if (existsSync(transcripts)) throw new Refusal(`${transcripts} already exists`);
  mkdirSync(repo, { recursive: true, mode: 0o700 });
  chmodSync(work, 0o700);
  writeFileSync(join(repo, "README.md"), "# agent-flow t3-record throwaway repo\n");
  const env = { ...io.env, ...GIT_ENV };
  const git = async (args: string[]) =>
    ok(await run({ program: "git", args, cwd: repo, timeoutMs: PROGRAM_TIMEOUT_MS, env }));
  await git(["init", "-q", "-b", "main"]);
  await git(["add", "README.md"]);
  await git([
    "-c",
    "user.name=agent-flow t3-record",
    "-c",
    "user.email=t3-record@localhost",
    "-c",
    "commit.gpgsign=false",
    "commit",
    "-q",
    "--no-verify",
    "-m",
    "throwaway repo for the T3 proof",
  ]);
  return repo;
}

interface Session {
  id: string;
  token: string;
  scopes: string[];
}

/** A new session; its token stays in memory, never in a file. */
async function issue(io: Io): Promise<Session> {
  const args = ["auth", "session", "issue"];
  for (const scope of SCOPES) args.push("--scope", scope);
  args.push("--ttl", "1h", "--label", "agent-flow t3-record", "--json");
  const stdout = await t3(io, args);
  let issued: { sessionId?: unknown; token?: unknown; scopes?: unknown };
  try {
    issued = JSON.parse(stdout) as typeof issued;
  } catch {
    // The parser's message could quote the output, and the output holds the token.
    throw new Refusal("t3 auth session issue printed no JSON");
  }
  if (typeof issued.sessionId !== "string" || typeof issued.token !== "string") {
    throw new Refusal("t3 auth session issue printed no session id and token");
  }
  const scopes = Array.isArray(issued.scopes) ? issued.scopes.map(String) : [];
  return { id: issued.sessionId, token: issued.token, scopes };
}

/** Refuses a token that carries more (or less) than the two orchestration scopes. */
function checkScopes(session: Session): void {
  const scopes = [...session.scopes].sort();
  if (scopes.join(" ") !== [...SCOPES].sort().join(" ")) {
    throw new Refusal(
      `the issued token carries ${scopes.join(", ") || "no scope"}, not only ${SCOPES.join(", ")}`,
    );
  }
}

async function revoke(io: Io, session: Session, say: (line: string) => void): Promise<string[]> {
  try {
    await t3(io, ["auth", "session", "revoke", session.id]);
    const listed = await t3(io, ["auth", "session", "list", "--json"]);
    if (listed.includes(session.id)) return [`left behind: session ${session.id}`];
    say(`session ${session.id} revoked`);
    return [];
  } catch (error) {
    return [`left behind: session ${session.id} (${refusal(error).message})`];
  }
}

// --- The socket ------------------------------------------------------------

type Exit = { _tag: "Success"; value: Json } | { _tag: "Failure"; cause: Json[] };
/** Who asks: the proof stops on a halt, the cleanup goes on. */
type Actor = "proof" | "cleanup";

interface ShellThread {
  [key: string]: Json | undefined;
  id: string;
  status?: string;
  activeRunId?: string | null;
  pendingRuntimeRequest?: JsonObject | null;
  pendingBackgroundTasks?: JsonObject[];
  lastError?: string | null;
  lastErrorClass?: string | null;
  lastErrorCode?: string | null;
  location?: string;
}

interface Pending {
  by: Actor;
  resolve: (exit: Exit) => void;
  reject: (error: Refusal) => void;
}

/**
 * One WebSocket to T3 speaking Effect RPC's JSON frames, recording every frame
 * of the current scene and keeping the throwaway project's shell state.
 */
class Socket {
  private next = 1;
  private readonly calls = new Map<string, Pending>();
  private readonly streams = new Map<string, (exit: Exit) => void>();
  private shellRequest: string | null = null;
  private scene: SceneName | null = null;
  private watchers: (() => void)[] = [];
  private closed: string | null = null;
  private halted: string | null = null;
  /** The shell said `synchronized`: its snapshot is whole. */
  synchronized = false;
  readonly threads = new Map<string, ShellThread>();
  readonly projects = new Map<string, JsonObject>();
  /** Every thread id sent in a launch, and every project id sent in a create. */
  readonly threadIds = new Set<string>();
  readonly projectIds = new Set<string>();
  /** Ids whose launch or create T3 answered with a failure: never made. */
  readonly neverMade = new Set<string>();
  readonly counts = new Map<SceneName, number>();

  private constructor(
    private readonly ws: WebSocket,
    private readonly options: Options,
    private readonly repo: string,
  ) {}

  static async open(options: Options, token: string, repo: string): Promise<Socket> {
    const url = `${options.url}?orchestrationProtocol=${ORCHESTRATION_PROTOCOL}`;
    const ws = new WebSocket(url, { headers: { Authorization: `Bearer ${token}` } });
    const socket = new Socket(ws, options, repo);
    const waitMs = Math.min(OPEN_TIMEOUT_MS, options.timeoutMs);
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      await new Promise<void>((resolve, reject) => {
        ws.onopen = () => resolve();
        ws.onerror = () => reject(new Refusal(`T3 at ${options.url} refused the socket`));
        timer = setTimeout(
          () =>
            reject(
              new Refusal(
                `T3 at ${options.url} did not open the socket within ${seconds(waitMs)} s`,
              ),
            ),
          waitMs,
        );
      });
    } catch (error) {
      ws.close();
      throw error;
    } finally {
      clearTimeout(timer);
    }
    ws.onmessage = (event) => socket.receive(String(event.data));
    ws.onclose = (event) => {
      socket.closed = `T3 closed the socket (${event.code}${event.reason ? `: ${firstLine(event.reason)}` : ""})`;
      for (const pending of socket.calls.values()) pending.reject(new Refusal(socket.closed));
      socket.calls.clear();
      socket.wake();
    };
    return socket;
  }

  /** Stops the proof's calls and waits; cleanup's go on. */
  haltProof(reason: string): void {
    this.halted = reason;
    for (const [id, pending] of this.calls) {
      if (pending.by !== "proof") continue;
      this.calls.delete(id);
      pending.reject(new Refusal(reason));
    }
    this.wake();
  }

  private stopped(by: Actor): string | null {
    return this.closed ?? (by === "proof" ? this.halted : null);
  }

  begin(scene: SceneName): void {
    this.scene = scene;
    mkdirSync(this.options.staging, { recursive: true });
    writeFileSync(this.file(scene), "");
    this.counts.set(scene, 0);
  }

  private file(scene: SceneName): string {
    return join(this.options.staging, `${scene}.jsonl`);
  }

  private record(dir: "out" | "in", frame: JsonObject): void {
    if (this.scene === null) return;
    appendFileSync(this.file(this.scene), `${JSON.stringify({ dir, frame })}\n`);
    this.counts.set(this.scene, (this.counts.get(this.scene) ?? 0) + 1);
  }

  private send(frame: JsonObject, by: Actor, recorded = true): void {
    const stopped = this.stopped(by);
    if (stopped !== null) throw new Refusal(stopped);
    if (recorded) this.record("out", frame);
    this.ws.send(JSON.stringify(frame));
  }

  /** One request and its Exit, success or failure. */
  async exit(tag: string, payload: JsonObject, by: Actor = "proof"): Promise<Exit> {
    const id = String(this.next++);
    let timer: ReturnType<typeof setTimeout> | undefined;
    return new Promise<Exit>((resolve, reject) => {
      this.calls.set(id, { by, resolve, reject });
      timer = setTimeout(() => {
        this.calls.delete(id);
        reject(new Refusal(`no answer to ${tag} within ${seconds(this.options.timeoutMs)} s`));
      }, this.options.timeoutMs);
      this.send({ _tag: "Request", id, tag, payload, headers: [] }, by);
    }).finally(() => clearTimeout(timer));
  }

  /** One request; its failure is a Refusal. */
  async call(tag: string, payload: JsonObject, by: Actor = "proof"): Promise<Json> {
    const exit = await this.exit(tag, payload, by);
    if (exit._tag === "Success") return exit.value;
    throw new Refusal(`${tag} failed: ${describeCause(exit.cause)}`);
  }

  /**
   * A stream request. The shell's chunks feed the shell state, and the proof
   * cannot go on without them: the shell stream ending ends it.
   */
  subscribe(tag: string, payload: JsonObject): void {
    const id = String(this.next++);
    const shell = tag === "orchestration.subscribeShell";
    if (shell) this.shellRequest = id;
    this.streams.set(id, (exit) => {
      if (shell && this.closed === null) {
        this.closed = `${tag} ended: ${exit._tag === "Failure" ? describeCause(exit.cause) : "no failure"}`;
        this.wake();
      }
    });
    this.send({ _tag: "Request", id, tag, payload, headers: [] }, "proof");
  }

  /** Ends every stream but the shell's, as a client leaving a thread does. */
  interruptStreams(): void {
    for (const requestId of [...this.streams.keys()]) {
      if (requestId === this.shellRequest) continue;
      this.streams.delete(requestId);
      if (this.closed === null) {
        this.send({ _tag: "Interrupt", requestId, interruptors: [] }, "cleanup");
      }
    }
  }

  private receive(text: string): void {
    let parsed: Json;
    try {
      parsed = JSON.parse(text) as Json;
    } catch {
      this.closed = "T3 sent a frame that is not JSON";
      this.wake();
      return;
    }
    for (const message of Array.isArray(parsed) ? parsed : [parsed]) {
      if (!isObject(message)) continue;
      if (message._tag === "Pong") continue;
      const requestId = typeof message.requestId === "string" ? message.requestId : null;
      if (message._tag === "Chunk" && requestId !== null) {
        if (this.closed === null) this.ws.send(JSON.stringify({ _tag: "Ack", requestId }));
        const values = Array.isArray(message.values) ? message.values : [];
        if (requestId === this.shellRequest) {
          for (const value of values) if (isObject(value)) this.applyShell(value);
          const kept = values.map((value) => this.ownShell(value)).filter((v) => v !== null);
          if (kept.length > 0) this.record("in", { ...message, values: kept });
        } else {
          this.record("in", message);
        }
      } else if (message._tag === "Exit" && requestId !== null) {
        this.record("in", message);
        const exit = isObject(message.exit) ? asExit(message.exit) : null;
        const pending = this.calls.get(requestId);
        this.calls.delete(requestId);
        const stream = this.streams.get(requestId);
        this.streams.delete(requestId);
        if (exit === null) pending?.reject(new Refusal(`T3 sent an Exit with no outcome`));
        else {
          pending?.resolve(exit);
          stream?.(exit);
        }
      } else {
        this.record("in", message);
        if (message._tag === "Defect" || message._tag === "ClientProtocolError") {
          this.closed = `T3 sent ${message._tag}`;
        }
      }
    }
    this.wake();
  }

  private applyShell(item: JsonObject): void {
    const kind = item.kind;
    if (kind === "synchronized") this.synchronized = true;
    if (kind === "snapshot" && isObject(item.snapshot)) {
      const snapshot = item.snapshot;
      for (const [list, location] of [
        ["threads", "active"],
        ["archivedThreads", "archive"],
      ] as const) {
        for (const thread of asObjects(snapshot[list])) {
          if (typeof thread.id === "string") {
            this.threads.set(thread.id, { ...(thread as ShellThread), location });
          }
        }
      }
      for (const project of asObjects(snapshot.projects)) {
        if (typeof project.id === "string") this.projects.set(project.id, project);
      }
    } else if (kind === "thread.updated" && isObject(item.thread)) {
      const thread = item.thread as ShellThread;
      this.threads.set(thread.id, { ...thread, location: String(item.location) });
    } else if (kind === "thread.patched" && typeof item.threadId === "string") {
      const before = this.threads.get(item.threadId);
      if (before !== undefined && isObject(item.patch)) {
        this.threads.set(item.threadId, { ...before, ...(item.patch as JsonObject) });
      }
    } else if (kind === "thread.removed" && typeof item.threadId === "string") {
      // T3 sends it on archive and on delete, both times from `active`.
      const before = this.threads.get(item.threadId);
      if (before !== undefined) this.threads.set(item.threadId, { ...before, location: "removed" });
    } else if (kind === "project.updated" && isObject(item.project)) {
      const project = item.project;
      if (typeof project.id === "string") this.projects.set(project.id, project);
    } else if (kind === "project.removed" && typeof item.projectId === "string") {
      this.projects.delete(item.projectId);
    }
  }

  /** The shell item as recorded: only the throwaway project's rows, or null. */
  private ownShell(value: Json): Json | null {
    if (!isObject(value)) return value;
    const ownThread = (thread: Json) =>
      isObject(thread) &&
      ((typeof thread.id === "string" && this.threadIds.has(thread.id)) ||
        (typeof thread.projectId === "string" && this.projectIds.has(thread.projectId)));
    const ownProject = (project: Json) =>
      isObject(project) &&
      ((typeof project.id === "string" && this.projectIds.has(project.id)) ||
        project.workspaceRoot === this.repo);
    switch (value.kind) {
      case "snapshot": {
        if (!isObject(value.snapshot)) return value;
        const snapshot = { ...value.snapshot };
        for (const list of ["threads", "archivedThreads"]) {
          if (Array.isArray(snapshot[list])) snapshot[list] = snapshot[list].filter(ownThread);
        }
        if (Array.isArray(snapshot.projects))
          snapshot.projects = snapshot.projects.filter(ownProject);
        const out: JsonObject = { ...value, snapshot };
        if (Array.isArray(value.resolvedRepositoryIdentityRoots)) {
          out.resolvedRepositoryIdentityRoots = value.resolvedRepositoryIdentityRoots.filter(
            (root) => typeof root === "string" && root.startsWith(this.options.work),
          );
        }
        return out;
      }
      case "thread.updated":
        return ownThread(value.thread ?? null) ? value : null;
      case "thread.patched":
      case "thread.removed":
        return typeof value.threadId === "string" && this.threadIds.has(value.threadId)
          ? value
          : null;
      case "project.updated":
        return ownProject(value.project ?? null) ? value : null;
      case "project.removed":
        return typeof value.projectId === "string" && this.projectIds.has(value.projectId)
          ? value
          : null;
      default:
        return value;
    }
  }

  private wake(): void {
    const watchers = this.watchers;
    this.watchers = [];
    for (const watcher of watchers) watcher();
  }

  /** Resolves once `holds` is true of the shell state; refuses at the timeout. */
  async until(
    what: string,
    holds: () => boolean,
    timeoutMs = this.options.timeoutMs,
    by: Actor = "proof",
  ): Promise<void> {
    const deadline = Date.now() + timeoutMs;
    for (;;) {
      const stopped = this.stopped(by);
      if (stopped !== null) throw new Refusal(stopped);
      if (holds()) return;
      const left = deadline - Date.now();
      if (left <= 0) throw new Refusal(`no ${what} within ${seconds(timeoutMs)} s`);
      await new Promise<void>((resolve) => {
        const timer = setTimeout(resolve, Math.min(left, 250));
        this.watchers.push(() => {
          clearTimeout(timer);
          resolve();
        });
      });
    }
  }

  get isClosed(): boolean {
    return this.closed !== null;
  }

  close(): void {
    this.ws.close();
  }
}

function asExit(exit: JsonObject): Exit | null {
  if (exit._tag === "Success") return { _tag: "Success", value: exit.value ?? null };
  if (exit._tag === "Failure") {
    return { _tag: "Failure", cause: Array.isArray(exit.cause) ? exit.cause : [] };
  }
  return null;
}

function describeCause(cause: Json[]): string {
  const first = cause.find(isObject);
  if (first === undefined) return "no cause";
  if (first._tag === "Fail" && isObject(first.error)) {
    const error = first.error;
    const message = typeof error.message === "string" ? `: ${firstLine(error.message)}` : "";
    return `${String(error._tag ?? "error")}${message}`;
  }
  if (first._tag === "Die") return `defect: ${firstLine(String(first.defect))}`;
  return String(first._tag);
}

/** The cause is T3 refusing the request (a `Fail`), not the transport. */
function isRpcError(exit: Exit): boolean {
  return exit._tag === "Failure" && exit.cause.some((c) => isObject(c) && c._tag === "Fail");
}

function seconds(ms: number): number {
  return Math.round(ms / 1000);
}

// --- The proof -------------------------------------------------------------

const SETTLED = new Set(["completed", "failed", "interrupted", "cancelled"]);

/** One message the consent proof sends, and how it must arrive. */
interface Consent {
  scene: SceneName;
  via: "launchThread" | "dispatchCommand";
  sent: { createdBy?: string; creationSource: string };
  text: string;
  /** A change to this one stops the proof (the daemon sends it so, or the web UI does). */
  mustArriveVerbatim: boolean;
  stored?: { createdBy: Json; creationSource: Json };
  reachedModel?: "verbatim" | "prefixed" | "changed";
  note?: string;
}

class Proof {
  private readonly made: { scene: string; thread: string }[] = [];
  private readonly consent: Consent[] = [];
  private projectId = "";
  private mainThread = "";
  private permissionThread = "";

  constructor(
    private readonly socket: Socket,
    private readonly options: Options,
    private readonly repo: string,
    private readonly version: string,
    private readonly say: (line: string) => void,
  ) {}

  private thread(id: string): ShellThread | undefined {
    return this.socket.threads.get(id);
  }

  private settled(id: string): boolean {
    const thread = this.thread(id);
    return thread !== undefined && thread.activeRunId === null && SETTLED.has(thread.status ?? "");
  }

  private async step(scene: SceneName, work: () => Promise<string>): Promise<void> {
    this.socket.begin(scene);
    try {
      this.say(`${scene}: ${await work()}`);
    } catch (error) {
      throw new Refusal(`${scene}: ${refusal(error).message}`);
    }
  }

  async run(): Promise<void> {
    const s = this.socket;
    await this.step("shell-subscribe", async () => {
      s.subscribe("orchestration.subscribeShell", { requestCompletionMarker: true });
      await s.until("synchronized shell", () => s.synchronized);
      await Bun.sleep(SETTLE_MS);
      return `snapshot of ${s.threads.size} threads and ${s.projects.size} projects`;
    });

    await this.step("project-create", async () => {
      const existing = [...s.projects.values()].find((p) => p.workspaceRoot === this.repo);
      if (existing !== undefined)
        throw new Refusal(`a T3 project is already rooted at ${this.repo}`);
      this.projectId = crypto.randomUUID();
      s.projectIds.add(this.projectId);
      const exit = await s.exit("projects.mutate", {
        type: "project.create",
        commandId: crypto.randomUUID(),
        projectId: this.projectId,
        title: "zz agent-flow t3-record",
        workspaceRoot: this.repo,
      });
      if (exit._tag === "Failure") {
        s.neverMade.add(this.projectId);
        throw new Refusal(`projects.mutate failed: ${describeCause(exit.cause)}`);
      }
      await s.until("project in the shell", () => s.projects.has(this.projectId));
      const root = isObject(exit.value) ? exit.value.workspaceRoot : null;
      return `project ${this.projectId} rooted at ${String(root)}`;
    });

    await this.step("launch-thread", async () => {
      const text = this.nonceText("reply with exactly READY and nothing else. Use no tool.");
      this.mainThread = await this.launch("launch-thread", {
        text,
        creationSource: "server",
        settle: false,
      });
      this.consent.push({
        scene: "launch-thread",
        via: "launchThread",
        sent: { creationSource: "server" },
        text,
        mustArriveVerbatim: true,
      });
      return `thread ${this.mainThread} on ${this.options.instance}/${this.options.model}, its first message in the launch`;
    });

    await this.step("thread-subscribe", async () => {
      s.subscribe("orchestration.subscribeThread", { threadId: this.mainThread });
      await s.until("settled first turn", () => this.settled(this.mainThread));
      return `turn ${this.thread(this.mainThread)?.status}; ${s.counts.get("thread-subscribe")} frames`;
    });

    await this.step("dispatch", () => this.dispatch("dispatch", "user", "web", true));
    await this.step("dispatch-server", () =>
      this.dispatch("dispatch-server", "user", "server", true),
    );
    await this.step("dispatch-agent-mcp", () =>
      this.dispatch("dispatch-agent-mcp", "agent", "mcp", false),
    );
    this.proveConsent();

    await this.step("projection", async () => {
      const projection = await s.call("orchestration.getThreadProjection", {
        threadId: this.mainThread,
      });
      const messages = isObject(projection) ? asObjects(projection.messages) : [];
      for (const row of this.consent) {
        const stored = messages.find(
          (m) => typeof m.text === "string" && m.text.startsWith(nonceOf(row.text)),
        );
        if (stored !== undefined) {
          row.stored = {
            createdBy: stored.createdBy ?? null,
            creationSource: stored.creationSource ?? null,
          };
        }
      }
      const pairs = this.consent.map(
        (row) =>
          `${row.via} sent (${row.sent.createdBy ?? "-"}, ${row.sent.creationSource}) stored (${String(row.stored?.createdBy ?? "?")}, ${String(row.stored?.creationSource ?? "?")})`,
      );
      return `thread ${this.mainThread}, ${messages.length} messages: ${pairs.join("; ")}`;
    });

    await this.step("rpc-error", async () => {
      const unknown = crypto.randomUUID();
      const exit = await s.exit("orchestration.getThreadProjection", { threadId: unknown });
      if (exit._tag === "Success")
        throw new Refusal(`T3 read thread ${unknown}, which is no thread`);
      return `getThreadProjection of an unknown thread failed: ${describeCause(exit.cause)}`;
    });

    await this.step("permission-prompt", async () => {
      const id = await this.launch("permission-prompt", {
        text: "Use the Bash tool to run exactly this command: mkdir agent-flow-proof. Do it now; do not ask me first.",
        runtimeMode: "approval-required",
        settle: false,
      });
      this.permissionThread = id;
      await s.until("pending permission prompt", () =>
        isObject(this.thread(id)?.pendingRuntimeRequest ?? null),
      );
      await s.call("orchestration.getThreadProjection", { threadId: id });
      const request = this.thread(id)?.pendingRuntimeRequest as JsonObject;
      return `pendingRuntimeRequest ${String(request.kind)} on thread ${id}, status ${this.thread(id)?.status}`;
    });

    await this.step("waiting-background", async () => {
      const id = await this.launch("waiting-background", {
        text: "Use the Bash tool with run_in_background set to true to run: sleep 40. Do not wait for it. End your turn at once, replying STARTED.",
        settle: false,
      });
      await s.until("finished turn with background work", () => {
        const thread = this.thread(id);
        return (
          thread !== undefined &&
          thread.activeRunId === null &&
          (thread.pendingBackgroundTasks ?? []).length > 0
        );
      });
      const tasks = this.thread(id)?.pendingBackgroundTasks ?? [];
      const kinds = tasks.map((task) => `${String(task.kind)}${task.awaited ? " (awaited)" : ""}`);
      return `status ${this.thread(id)?.status} with background work: ${kinds.join(", ")}`;
    });

    await this.step("failed-api-error", async () => {
      const id = await this.launch("failed-api-error", {
        text: "Reply with OK.",
        model: NO_SUCH_MODEL,
      });
      return this.failure(id);
    });

    await this.step("failed-workspace-missing", async () => {
      const id = await this.launch("failed-workspace-missing", {
        text: "Reply with OK.",
        workspace: {
          type: "existing_worktree",
          worktreePath: join(this.options.work, "no-such-worktree"),
        },
      });
      return this.failure(id);
    });

    await this.step("cancelled-queued", async () => {
      const id = await this.launch("cancelled-queued", {
        text: "Use the Bash tool to run exactly this command: sleep 30. Then reply DONE.",
        settle: false,
      });
      await s.until("running turn", () => typeof this.thread(id)?.activeRunId === "string");
      await s.call("orchestration.dispatchCommand", {
        ...this.message(id, "user", "server", "Reply with OK."),
        dispatchMode: { type: "queue_after_active" },
      });
      const projection = await s.call("orchestration.getThreadProjection", { threadId: id });
      const runs = isObject(projection) ? asObjects(projection.runs) : [];
      const queued = runs.find((run) => run.status === "queued" && typeof run.id === "string");
      if (queued === undefined)
        throw new Refusal("no queued run after a queue_after_active dispatch");
      // A stop holds the queue: the queued run never starts, and cancelling it
      // after the stop leaves it the thread's latest run.
      await s.call("orchestration.dispatchCommand", {
        type: "thread.stop",
        commandId: crypto.randomUUID(),
        threadId: id,
      });
      await s.until("stopped thread", () => this.settled(id));
      await s.call("orchestration.dispatchCommand", {
        type: "queued-run.cancel",
        commandId: crypto.randomUUID(),
        threadId: id,
        runId: queued.id as string,
      });
      await s.until("cancelled thread", () => this.thread(id)?.status === "cancelled");
      return `queued run ${String(queued.id)} cancelled: thread status cancelled, activeRunId ${String(this.thread(id)?.activeRunId ?? null)}`;
    });

    await this.step("interrupted-stop", async () => {
      const id = this.permissionThread;
      if (id === "") throw new Refusal("no permission-prompt thread to stop");
      await s.call("orchestration.dispatchCommand", {
        type: "thread.stop",
        commandId: crypto.randomUUID(),
        threadId: id,
      });
      await s.until("interrupted thread", () => this.settled(id));
      return this.failure(id);
    });

    await this.step("archive", async () => {
      await s.call("orchestration.dispatchCommand", {
        type: "thread.archive",
        commandId: crypto.randomUUID(),
        threadId: this.mainThread,
      });
      await s.until("archived thread", () => this.thread(this.mainThread)?.location !== "active");
      return `thread ${this.mainThread} archived`;
    });

    this.writeManifest();
  }

  private nonceText(ask: string): string {
    return `AF-PROOF-${crypto.randomUUID().slice(0, 8)} · agent-flow t3-record: ${ask}`;
  }

  private message(threadId: string, createdBy: string, creationSource: string, text: string) {
    return {
      type: "message.dispatch",
      commandId: crypto.randomUUID(),
      createdBy,
      creationSource,
      threadId,
      messageId: crypto.randomUUID(),
      text,
      attachments: [],
    };
  }

  /** Dispatches a consent-proof message to the main thread and waits out its turn. */
  private async dispatch(
    scene: SceneName,
    createdBy: string,
    creationSource: string,
    mustArriveVerbatim: boolean,
  ): Promise<string> {
    const s = this.socket;
    const text = this.nonceText("reply with exactly DONE and nothing else. Use no tool.");
    const before = this.thread(this.mainThread)?.latestRunId;
    const result = await s.call("orchestration.dispatchCommand", {
      ...this.message(this.mainThread, createdBy, creationSource, text),
      dispatchMode: { type: "start_immediately" },
    });
    this.consent.push({
      scene,
      via: "dispatchCommand",
      sent: { createdBy, creationSource },
      text,
      mustArriveVerbatim,
    });
    await s.until(
      "settled dispatched turn",
      () => this.thread(this.mainThread)?.latestRunId !== before && this.settled(this.mainThread),
    );
    const sequence = isObject(result) ? result.sequence : null;
    return `(${createdBy}, ${creationSource}) sequence ${String(sequence)}, turn ${this.thread(this.mainThread)?.status}`;
  }

  private async launch(
    scene: string,
    how: {
      text: string;
      model?: string;
      runtimeMode?: string;
      workspace?: JsonObject;
      creationSource?: string;
      settle?: boolean;
    },
  ): Promise<string> {
    const s = this.socket;
    const threadId = crypto.randomUUID();
    s.threadIds.add(threadId);
    this.made.push({ scene, thread: threadId });
    const exit = await s.exit("orchestration.launchThread", {
      commandId: crypto.randomUUID(),
      threadId,
      projectId: this.projectId,
      title: `agent-flow t3-record: ${scene}`,
      modelSelection: { instanceId: this.options.instance, model: how.model ?? this.options.model },
      runtimeMode: how.runtimeMode ?? "full-access",
      interactionMode: "default",
      workspaceStrategy: how.workspace ?? { type: "root" },
      ...(how.creationSource === undefined ? {} : { creationSource: how.creationSource }),
      initialMessage: { text: how.text, attachments: [] },
    });
    if (exit._tag === "Failure") {
      if (isRpcError(exit)) s.neverMade.add(threadId);
      throw new Refusal(`orchestration.launchThread failed: ${describeCause(exit.cause)}`);
    }
    if (how.settle !== false) {
      await s.until("settled run", () => this.settled(threadId));
    } else {
      await s.until("thread in the shell", () => s.threads.has(threadId));
    }
    return threadId;
  }

  private failure(id: string): string {
    const thread = this.thread(id);
    const error = thread?.lastError ? `: ${firstLine(thread.lastError).slice(0, 120)}` : "";
    return `${thread?.status}, lastErrorClass ${thread?.lastErrorClass ?? null}, lastErrorCode ${thread?.lastErrorCode ?? null}${error}`;
  }

  /**
   * How each consent-proof message reached Claude, read from the throwaway
   * repo's transcript: verbatim, or with a note before it (ADR 0030). A change
   * to a message that must arrive verbatim stops the proof.
   */
  private proveConsent(): void {
    const folder = transcriptFolder(this.options.home, this.repo);
    const heard = transcriptUserTexts(folder);
    for (const row of this.consent) {
      const got = heard.find((text) => text.includes(nonceOf(row.text)));
      if (got === undefined) {
        throw new Refusal(
          `no Claude transcript under ${folder} holds the message sent as ${nonceOf(row.text)}`,
        );
      }
      if (got === row.text) row.reachedModel = "verbatim";
      else if (got.endsWith(row.text)) {
        row.reachedModel = "prefixed";
        row.note = got.slice(0, got.length - row.text.length).trim();
      } else row.reachedModel = "changed";
      const pair = `(${row.sent.createdBy ?? "user"}, ${row.sent.creationSource})`;
      const how = row.reachedModel === "prefixed" ? `prefixed with ${row.note}` : row.reachedModel;
      this.say(`consent: ${row.via} ${pair} reached the model ${how}`);
      if (row.mustArriveVerbatim && row.reachedModel !== "verbatim") {
        throw new Refusal(
          `the message sent by ${row.via} ${pair} reached the model changed: ${JSON.stringify(got.slice(0, 120))}`,
        );
      }
    }
  }

  private writeManifest(): void {
    const manifest = {
      t3: this.version,
      url: exampleUrl(this.options.url),
      orchestrationProtocol: ORCHESTRATION_PROTOCOL,
      scopes: SCOPES,
      instance: this.options.instance,
      model: this.options.model,
      noSuchModel: NO_SUCH_MODEL,
      work: this.options.work,
      repo: this.repo,
      projectId: this.projectId,
      threads: Object.fromEntries(this.made.map((m) => [m.scene, m.thread])),
      consent: this.consent.map((row) => ({
        scene: row.scene,
        via: row.via,
        sent: { createdBy: row.sent.createdBy ?? null, creationSource: row.sent.creationSource },
        stored: row.stored ?? null,
        reachedModel: row.reachedModel ?? null,
        note: row.note ?? null,
      })),
      scenes: SCENES.map((scene) => `${scene}.jsonl`),
    };
    writeFileSync(
      join(this.options.staging, "manifest.json"),
      `${JSON.stringify(manifest, null, 2)}\n`,
    );
  }
}

/** A consent-proof text's first word, unique to it. */
function nonceOf(text: string): string {
  return text.slice(0, text.indexOf(" "));
}

/** Every user message's text in the Claude transcripts under `folder`. */
function transcriptUserTexts(folder: string): string[] {
  const texts: string[] = [];
  const files = existsSync(folder) ? readdirSync(folder).filter((f) => f.endsWith(".jsonl")) : [];
  for (const file of files) {
    for (const line of readFileSync(join(folder, file), "utf8").split("\n")) {
      if (line.trim() === "") continue;
      let entry: JsonObject;
      try {
        entry = JSON.parse(line) as JsonObject;
      } catch {
        continue;
      }
      if (entry.type === "user" && isObject(entry.message)) {
        texts.push(contentText(entry.message.content ?? null));
      }
    }
  }
  return texts;
}

/** The Claude transcript folder of a repo path. */
export function transcriptFolder(home: string, repo: string): string {
  return join(home, ".claude", "projects", repo.replace(/[^A-Za-z0-9]/g, "-"));
}

/** Removes the throwaway repo's Claude transcripts: the proof leaves nothing behind. */
function forgetTranscript(home: string, repo: string, say: (line: string) => void): void {
  const folder = transcriptFolder(home, repo);
  if (!existsSync(folder)) return;
  rmSync(folder, { recursive: true, force: true });
  say(`removed the throwaway repo's Claude transcripts (${folder})`);
}

function contentText(content: Json): string {
  if (typeof content === "string") return content;
  return asObjects(content)
    .map((block) => (typeof block.text === "string" ? block.text : ""))
    .join("");
}

// --- Cleanup ---------------------------------------------------------------

/**
 * Stops, archives and deletes every thread the proof launched and deletes
 * every project it created, whether or not the shell showed them, recording
 * it all as the cleanup scene. Returns what it could not remove, one entry
 * each.
 */
async function cleanUp(socket: Socket, say: (line: string) => void): Promise<string[]> {
  socket.begin("cleanup");
  const left: string[] = [];
  try {
    socket.interruptStreams();
  } catch (error) {
    refusal(error);
  }
  const command = (type: string, threadId: string) =>
    socket.call(
      "orchestration.dispatchCommand",
      { type, commandId: crypto.randomUUID(), threadId },
      "cleanup",
    );
  const wait = (what: string, holds: () => boolean) =>
    socket.until(what, holds, STOP_WAIT_MS, "cleanup");
  let deleted = 0;
  let never = 0;
  for (const id of socket.threadIds) {
    if (socket.neverMade.has(id)) {
      never += 1;
      continue;
    }
    try {
      const shown = socket.threads.get(id);
      // A thread the shell never showed may not exist: its stop and archive may fail.
      const attempt = async (type: string) => {
        try {
          await command(type, id);
        } catch (error) {
          if (shown !== undefined) throw error;
          refusal(error);
        }
      };
      if (shown === undefined || live(shown)) {
        await attempt("thread.stop");
        // The stop lands a moment later; delete only a thread at rest.
        await wait("stopped thread", () => !live(socket.threads.get(id))).catch(refusal);
      }
      if (socket.threads.get(id)?.location !== "removed") await attempt("thread.archive");
      await command("thread.delete", id);
      deleted += 1;
    } catch (error) {
      const reason = refusal(error).message;
      if (await absent(socket, id)) never += 1;
      else left.push(`left behind: thread ${id} (${reason})`);
    }
  }
  let projects = 0;
  for (const id of socket.projectIds) {
    if (socket.neverMade.has(id)) continue;
    try {
      await socket.call(
        "projects.mutate",
        { type: "project.delete", commandId: crypto.randomUUID(), projectId: id },
        "cleanup",
      );
      await wait("project removed", () => !socket.projects.has(id));
      projects += 1;
    } catch (error) {
      left.push(`left behind: project ${id} (${refusal(error).message})`);
    }
  }
  socket.close();
  if (left.length === 0) {
    const unmade = never > 0 ? `; ${never} launched but never made` : "";
    say(
      `cleanup: ${deleted} threads stopped, archived and deleted; ${projects} project deleted${unmade}`,
    );
  }
  return left;
}

/** T3 answers that it has no such thread: a launch it never carried out. */
async function absent(socket: Socket, threadId: string): Promise<boolean> {
  if (socket.isClosed) return false;
  try {
    const exit = await socket.exit("orchestration.getThreadProjection", { threadId }, "cleanup");
    return isRpcError(exit);
  } catch (error) {
    refusal(error);
    return false;
  }
}

/** A run, a prompt or background work still holds the thread. */
function live(thread: ShellThread | undefined): boolean {
  return (
    thread !== undefined &&
    (thread.activeRunId !== null ||
      isObject(thread.pendingRuntimeRequest ?? null) ||
      (thread.pendingBackgroundTasks ?? []).length > 0)
  );
}

function isObject(value: Json | undefined): value is JsonObject {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function asObjects(value: Json | undefined): JsonObject[] {
  return Array.isArray(value) ? value.filter(isObject) : [];
}

if (import.meta.main) await runMain(NAME, main);
