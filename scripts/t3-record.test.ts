// Tests for scripts/t3-record.ts (RCH-3, RCH-7; SCR-5): main in-process with
// testIo over a temp dir. T3's socket is an in-process fake on 127.0.0.1 that
// answers like T3 0.1.15 (the shapes of crates/t3/fixtures/t3-0.1.15) and
// writes the Claude transcript the proof reads; t3 and git are EXE-6's fake on
// a temp PATH. Nothing real runs and nothing leaves the process.
import { afterAll, afterEach, beforeEach, describe, expect, test } from "bun:test";
import {
  appendFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { type Answer, FAKES_ENV, readLog, writeFake, writeScript } from "../test/fakes/fake.ts";
import { type Io, testIo } from "./lib/io.ts";
import { main, NO_SUCH_MODEL, SCENES, SCOPES, transcriptFolder } from "./t3-record.ts";

const TOKEN = "t3-record-test-token-0123456789";
const SESSION = "5e55a0b1-0000-4000-8000-000000000001";
const OTHER_PROJECT = "other-project";
const OTHER_THREAD = "other-thread";
/** T3's note before a message an agent sent through its tools. */
const AGENT_NOTE =
  "[T3 Code: this message came through T3 Code's tools, not from the user typing in this chat.]";

type Obj = Record<string, unknown>;

interface FakeOptions {
  /** Put this before every user message in the transcript. */
  prefix?: string;
  /** Keep a message's createdBy as sent (T3 makes it `user`), so (agent, mcp) gets T3's note. */
  honourAgent?: boolean;
  /** thread.delete fails. */
  failDelete?: boolean;
  /** No run ever settles. */
  neverSettle?: boolean;
  /** An approval-required launch makes its thread but never answers, nor shows it. */
  silentApprovalLaunch?: boolean;
  /** A launch on NO_SUCH_MODEL fails, making nothing. */
  failBadModelLaunch?: boolean;
  /** A created project never shows in the shell. */
  hideProject?: boolean;
  /** Called on every request, before the fake answers it. */
  onRequest?: (frame: Obj) => void;
}

interface Run {
  id: string;
  status: string;
}

/** T3 0.1.15's orchestration socket, as far as the proof uses it. */
class FakeT3 {
  readonly received: Obj[] = [];
  readonly upgrades: { path: string; authorization: string | null }[] = [];
  readonly threads = new Map<string, Obj>();
  readonly projects = new Map<string, Obj>();
  readonly messages = new Map<string, Obj[]>();
  readonly runs = new Map<string, Run[]>();
  private shellId: string | null = null;
  private sequence = 100;
  private socket: Bun.ServerWebSocket<unknown> | null = null;
  readonly server: ReturnType<typeof Bun.serve>;

  constructor(
    private readonly home: string,
    private readonly options: FakeOptions = {},
  ) {
    this.server = Bun.serve({
      hostname: "127.0.0.1",
      port: 0,
      fetch: (request, server) => {
        const url = new URL(request.url);
        const authorization = request.headers.get("authorization");
        this.upgrades.push({ path: `${url.pathname}${url.search}`, authorization });
        if (authorization !== `Bearer ${TOKEN}`) return new Response("no", { status: 401 });
        if (server.upgrade(request, { data: undefined })) return undefined;
        return new Response("no", { status: 400 });
      },
      websocket: {
        open: (ws) => {
          this.socket = ws;
        },
        message: (_ws, data) => this.receive(String(data)),
      },
    });
  }

  get url(): string {
    return `ws://127.0.0.1:${this.server.port}/ws`;
  }

  stop(): void {
    this.server.stop(true);
  }

  private send(frame: Obj): void {
    this.socket?.send(JSON.stringify(frame));
  }

  private exit(requestId: string, value: unknown): void {
    this.send({ _tag: "Exit", requestId, exit: { _tag: "Success", value } });
  }

  private fail(requestId: string, tag: string, message: string): void {
    const error = { _tag: tag, message };
    this.send({
      _tag: "Exit",
      requestId,
      exit: { _tag: "Failure", cause: [{ _tag: "Fail", error }] },
    });
  }

  private shell(...values: Obj[]): void {
    if (this.shellId === null) return;
    this.send({ _tag: "Pong" });
    this.send({ _tag: "Chunk", requestId: this.shellId, values });
  }

  private next(): number {
    this.sequence += 1;
    return this.sequence;
  }

  private update(id: string, change: Obj, shown = true): void {
    const before = this.threads.get(id);
    if (before === undefined) return; // deleted: T3 sends nothing more of it
    const thread = { ...before, ...change };
    this.threads.set(id, thread);
    if (shown) {
      this.shell({ kind: "thread.updated", sequence: this.next(), location: "active", thread });
    }
  }

  private later(work: () => void): void {
    setTimeout(work, 20);
  }

  /** Stores a message as T3 does: a socket client's message is the user's. */
  private store(threadId: string, text: string, createdBy: unknown, source: unknown): Obj {
    const message = {
      id: `message-${this.next()}`,
      role: "user",
      text,
      createdBy: this.options.honourAgent ? (createdBy ?? "user") : "user",
      creationSource: source ?? "web",
    };
    this.messages.set(threadId, [...(this.messages.get(threadId) ?? []), message]);
    return message;
  }

  /** What the provider would hear: the transcript Claude writes for the repo. */
  private hear(threadId: string, message: Obj): void {
    const thread = this.threads.get(threadId) as Obj;
    const project = this.projects.get(String(thread.projectId)) as Obj;
    const folder = transcriptFolder(this.home, String(project.workspaceRoot));
    mkdirSync(folder, { recursive: true });
    const agent = message.createdBy === "agent" && message.creationSource === "mcp";
    const text = agent ? `${AGENT_NOTE}\n\n${message.text}` : String(message.text);
    const entry = {
      type: "user",
      message: { role: "user", content: `${this.options.prefix ?? ""}${text}` },
    };
    appendFileSync(join(folder, `${threadId}.jsonl`), `${JSON.stringify(entry)}\n`);
  }

  private run(threadId: string, message: Obj, shown = true): void {
    const thread = this.threads.get(threadId) as Obj;
    const selection = thread.modelSelection as Obj;
    const strategy = thread.workspaceStrategy as Obj;
    const runId = `run-${this.next()}`;
    this.runs.set(threadId, [...(this.runs.get(threadId) ?? []), { id: runId, status: "running" }]);
    this.update(threadId, { status: "running", activeRunId: runId, latestRunId: runId }, shown);
    const text = String(message.text);
    this.later(() => {
      if (selection.model === NO_SUCH_MODEL) {
        this.update(threadId, {
          status: "failed",
          activeRunId: null,
          lastError: `API Error: 400 unknown provider for model ${NO_SUCH_MODEL}`,
          lastErrorClass: "provider_error",
          lastErrorCode: "api_error_400",
        });
        return;
      }
      if (strategy.type === "existing_worktree") {
        this.update(threadId, {
          status: "failed",
          activeRunId: null,
          lastError: "The thread's worktree is missing.",
          lastErrorClass: "provider_error",
          lastErrorCode: "t3_workspace_missing",
        });
        return;
      }
      this.hear(threadId, message);
      if (thread.runtimeMode === "approval-required") {
        this.update(
          threadId,
          {
            pendingRuntimeRequest: {
              id: "request-1",
              kind: "command",
              createdAt: "2026-12-11T00:00:00Z",
            },
          },
          shown,
        );
      } else if (text.includes("run_in_background")) {
        this.update(threadId, {
          status: "completed",
          activeRunId: null,
          pendingBackgroundTasks: [{ id: "task-1", kind: "command", awaited: true }],
        });
      } else if (!this.options.neverSettle && !text.includes("sleep 30")) {
        this.update(threadId, { status: "completed", activeRunId: null });
      }
    });
  }

  private receive(text: string): void {
    const frame = JSON.parse(text) as Obj;
    this.received.push(frame);
    if (frame._tag === "Interrupt") {
      const requestId = String(frame.requestId);
      this.send({
        _tag: "Exit",
        requestId,
        exit: { _tag: "Failure", cause: [{ _tag: "Interrupt" }] },
      });
      return;
    }
    if (frame._tag !== "Request") return;
    this.options.onRequest?.(frame);
    const id = String(frame.id);
    const payload = frame.payload as Obj;
    switch (frame.tag) {
      case "orchestration.subscribeShell": {
        this.shellId = id;
        this.projects.set(OTHER_PROJECT, { id: OTHER_PROJECT, workspaceRoot: "/elsewhere" });
        const other = { id: OTHER_THREAD, projectId: OTHER_PROJECT, status: "running" };
        this.shell({
          kind: "snapshot",
          snapshot: {
            schemaVersion: 1,
            snapshotSequence: this.sequence,
            threads: [other],
            archivedThreads: [],
            projects: [this.projects.get(OTHER_PROJECT) as Obj],
          },
          resolvedRepositoryIdentityRoots: ["/elsewhere"],
        });
        this.shell({ kind: "synchronized", throughSequence: this.sequence });
        this.shell({
          kind: "thread.updated",
          sequence: this.next(),
          location: "active",
          thread: other,
        });
        return;
      }
      case "projects.mutate": {
        const projectId = String(payload.projectId);
        if (payload.type === "project.create") {
          const project = {
            id: projectId,
            title: payload.title,
            workspaceRoot: payload.workspaceRoot,
          };
          this.projects.set(projectId, project);
          this.exit(id, project);
          if (!this.options.hideProject) {
            this.shell({ kind: "project.updated", sequence: this.next(), project });
          }
        } else {
          this.exit(id, {
            ...(this.projects.get(projectId) as Obj),
            deletedAt: "2026-12-11T00:00:00Z",
          });
          this.projects.delete(projectId);
          this.shell({ kind: "project.removed", sequence: this.next(), projectId });
        }
        return;
      }
      case "orchestration.launchThread": {
        const threadId = String(payload.threadId);
        const selection = payload.modelSelection as Obj;
        if (this.options.failBadModelLaunch && selection.model === NO_SUCH_MODEL) {
          this.fail(id, "OrchestrationV2ThreadLaunchError", "no such model");
          return;
        }
        this.threads.set(threadId, {
          id: threadId,
          projectId: payload.projectId,
          status: "idle",
          activeRunId: null,
          latestRunId: null,
          modelSelection: payload.modelSelection,
          workspaceStrategy: payload.workspaceStrategy,
          runtimeMode: payload.runtimeMode,
          pendingRuntimeRequest: null,
          pendingBackgroundTasks: [],
          lastError: null,
          lastErrorClass: null,
          lastErrorCode: null,
        });
        const initial = payload.initialMessage as Obj;
        const message = this.store(threadId, String(initial.text), "user", payload.creationSource);
        if (this.options.silentApprovalLaunch && payload.runtimeMode === "approval-required") {
          this.run(threadId, message, false);
          return;
        }
        this.exit(id, { threadId, resumed: false, sequence: this.next(), projection: {} });
        this.run(threadId, message);
        return;
      }
      case "orchestration.subscribeThread":
        this.send({
          _tag: "Chunk",
          requestId: id,
          values: [{ kind: "snapshot", snapshot: { thread: { id: payload.threadId } } }],
        });
        return;
      case "orchestration.getThreadProjection": {
        const threadId = String(payload.threadId);
        if (!this.threads.has(threadId)) {
          this.fail(id, "OrchestrationV2GetThreadProjectionError", `no thread ${threadId}`);
          return;
        }
        this.exit(id, {
          thread: { id: threadId },
          messages: this.messages.get(threadId) ?? [],
          runs: this.runs.get(threadId) ?? [],
        });
        return;
      }
      case "orchestration.dispatchCommand":
        this.command(id, payload);
        return;
      default:
        this.fail(id, "RpcError", `no method ${String(frame.tag)}`);
    }
  }

  private command(id: string, payload: Obj): void {
    const threadId = String(payload.threadId);
    if (!this.threads.has(threadId)) {
      this.fail(id, "OrchestrationDispatchCommandError", `no thread ${threadId}`);
      return;
    }
    switch (payload.type) {
      case "message.dispatch": {
        this.exit(id, { sequence: this.next() });
        const message = this.store(
          threadId,
          String(payload.text),
          payload.createdBy,
          payload.creationSource,
        );
        const mode = payload.dispatchMode as Obj;
        const thread = this.threads.get(threadId) as Obj;
        if (mode.type === "queue_after_active" && thread.activeRunId !== null) {
          const runs = this.runs.get(threadId) ?? [];
          this.runs.set(threadId, [...runs, { id: `run-${this.next()}`, status: "queued" }]);
          return;
        }
        this.run(threadId, message);
        return;
      }
      case "queued-run.cancel": {
        const run = (this.runs.get(threadId) ?? []).find((r) => r.id === payload.runId);
        if (run === undefined || run.status !== "queued") {
          this.fail(id, "OrchestrationDispatchCommandError", "not queued");
          return;
        }
        run.status = "cancelled";
        this.exit(id, { sequence: this.next() });
        this.update(threadId, { status: "cancelled", latestRunId: run.id });
        return;
      }
      case "thread.stop":
        this.exit(id, { sequence: this.next() });
        this.later(() =>
          this.update(threadId, {
            status: "interrupted",
            activeRunId: null,
            pendingRuntimeRequest: null,
            pendingBackgroundTasks: [],
          }),
        );
        return;
      case "thread.archive":
        this.exit(id, { sequence: this.next() });
        this.threads.set(threadId, { ...(this.threads.get(threadId) as Obj), archived: true });
        this.shell({ kind: "thread.removed", sequence: this.next(), location: "active", threadId });
        return;
      case "thread.delete":
        if (this.options.failDelete) {
          this.fail(id, "OrchestrationDispatchCommandError", "the thread cannot be deleted");
          return;
        }
        this.exit(id, { sequence: this.next() });
        this.threads.delete(threadId);
        this.shell({ kind: "thread.removed", sequence: this.next(), location: "active", threadId });
        return;
      default:
        this.fail(id, "OrchestrationDispatchCommandError", `no command ${String(payload.type)}`);
    }
  }
}

const temps: string[] = [];
function temp(prefix: string): string {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  temps.push(dir);
  return dir;
}
afterAll(() => {
  for (const dir of temps) rmSync(dir, { recursive: true, force: true });
});

let home: string;
let fakes: string;
let env: Record<string, string>;
let fake: FakeT3 | undefined;
let stops: (() => void)[] = [];

beforeEach(() => {
  home = temp("t3-record-test-");
  const bin = join(home, "bin");
  fakes = join(home, "fakes");
  for (const name of ["t3", "git"]) writeFake(bin, name);
  env = { PATH: bin, [FAKES_ENV]: fakes, HOME: home };
  writeScript(fakes, "t3", { answers: t3Answers() });
  writeScript(fakes, "git", { answers: [{ argv: ["**"] }] });
});
afterEach(() => {
  fake?.stop();
  fake = undefined;
  for (const stop of stops) stop();
  stops = [];
});

function t3Answers(
  over: { version?: string; scopes?: string[]; listed?: string; revoke?: Answer } = {},
): Answer[] {
  const issued = {
    sessionId: SESSION,
    token: TOKEN,
    method: "bearer-access-token",
    scopes: over.scopes ?? [...SCOPES],
    subject: "cli-issued-session",
  };
  return [
    { argv: ["--version"], stdout: `t3 v${over.version ?? "0.1.15"}\n` },
    { argv: ["auth", "session", "issue", "**"], stdout: `${JSON.stringify(issued)}\n` },
    over.revoke ?? { argv: ["auth", "session", "revoke", SESSION] },
    { argv: ["auth", "session", "list", "--json"], stdout: over.listed ?? "[]\n" },
  ];
}

function start(options: FakeOptions = {}): FakeT3 {
  fake = new FakeT3(home, options);
  return fake;
}

const OUT = () => join(home, "fixtures", "t3-0.1.15");

function args(url: string, over: { out?: string; timeout?: string } = {}): string[] {
  return [
    "--url",
    url,
    "--instance",
    "claude-test",
    "--model",
    "claude-test-model",
    "--work",
    join(home, "work"),
    "--out",
    over.out ?? OUT(),
    "--timeout",
    over.timeout ?? "10",
  ];
}

async function record(url: string, over: { out?: string; timeout?: string; io?: Io } = {}) {
  const io = testIo({ env, cwd: home });
  const code = await main(args(url, over), over.io ?? io);
  return { code, io };
}

function lines(path: string): { dir: string; frame: Obj }[] {
  return readFileSync(path, "utf8")
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line) as { dir: string; frame: Obj });
}

function sent(t3: FakeT3, type: string): Obj[] {
  return t3.received.filter(
    (frame) => frame._tag === "Request" && (frame.payload as Obj | undefined)?.type === type,
  );
}

/** The payload of each launchThread request, in order. */
function launches(t3: FakeT3): Obj[] {
  return t3.received
    .filter((frame) => frame._tag === "Request" && frame.tag === "orchestration.launchThread")
    .map((frame) => frame.payload as Obj);
}

/** Every file under `dir`, recursively. */
function files(dir: string): string[] {
  if (!existsSync(dir)) return [];
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => join(entry.parentPath, entry.name));
}

/** T3 holds nothing the run made, and the token and transcripts are gone. */
function nothingLeft(t3: FakeT3): void {
  expect([...t3.threads.keys()]).toEqual([]);
  expect([...t3.projects.keys()]).toEqual([OTHER_PROJECT]);
  expect(readLog(fakes, "t3")).toContainEqual(["auth", "session", "revoke", SESSION]);
  const projects = join(home, ".claude", "projects");
  expect(existsSync(projects) ? readdirSync(projects) : []).toEqual([]);
}

describe("t3-record", () => {
  test("records every scene, proves consent, and leaves nothing behind", async () => {
    const t3 = start();
    const out = OUT();
    mkdirSync(out, { recursive: true });
    writeFileSync(join(out, "README.md"), "kept\n");
    const { code, io } = await record(t3.url);

    expect(io.stderr).toEqual([]);
    expect(code).toBe(0);
    expect(readdirSync(out).sort()).toEqual(
      [...SCENES.map((scene) => `${scene}.jsonl`), "manifest.json", "README.md"].sort(),
    );
    expect(readFileSync(join(out, "README.md"), "utf8")).toBe("kept\n");
    expect(t3.upgrades).toEqual([
      { path: "/ws?orchestrationProtocol=2", authorization: `Bearer ${TOKEN}` },
    ]);
    const text = io.stdout.join("\n");
    expect(text).toContain("t3 v0.1.15 at ");
    expect(text).toContain(
      `token: session ${SESSION} with orchestration:read, orchestration:operate (in memory only)`,
    );
    for (const pair of [
      "launchThread (user, server)",
      "dispatchCommand (user, web)",
      "dispatchCommand (user, server)",
      "dispatchCommand (agent, mcp)",
    ]) {
      expect(text).toContain(`consent: ${pair} reached the model verbatim`);
    }
    expect(text).toContain(
      "rpc-error: getThreadProjection of an unknown thread failed: OrchestrationV2GetThreadProjectionError",
    );
    expect(text).toContain("permission-prompt: pendingRuntimeRequest command");
    expect(text).toContain(
      "waiting-background: status completed with background work: command (awaited)",
    );
    expect(text).toContain(
      "failed-api-error: failed, lastErrorClass provider_error, lastErrorCode api_error_400",
    );
    expect(text).toContain(
      "failed-workspace-missing: failed, lastErrorClass provider_error, lastErrorCode t3_workspace_missing",
    );
    expect(text).toContain("cancelled-queued: queued run run-");
    expect(text).toContain("interrupted-stop: interrupted");
    expect(text).toContain("cleanup: 6 threads stopped, archived and deleted; 1 project deleted");
    expect(text).toContain(`session ${SESSION} revoked`);
    expect(io.stdout.at(-1)).toBe(`wrote ${SCENES.length} scenes and manifest.json to ${out}`);
    nothingLeft(t3);
  });

  test("launches as (user, server); records each consent pair as sent, stored and heard", async () => {
    const t3 = start();
    await record(t3.url);
    expect(launches(t3)[0]?.creationSource).toBe("server");
    const manifest = JSON.parse(readFileSync(join(OUT(), "manifest.json"), "utf8"));
    // An example host, never the one it dialled, which may be a private address.
    expect(manifest.url).toBe(`ws://100.64.0.7:${new URL(t3.url).port}/ws`);
    expect(manifest.consent).toEqual([
      {
        scene: "launch-thread",
        via: "launchThread",
        sent: { createdBy: null, creationSource: "server" },
        stored: { createdBy: "user", creationSource: "server" },
        reachedModel: "verbatim",
        note: null,
      },
      ...[
        ["dispatch", "user", "web"],
        ["dispatch-server", "user", "server"],
        ["dispatch-agent-mcp", "agent", "mcp"],
      ].map(([scene, createdBy, creationSource]) => ({
        scene,
        via: "dispatchCommand",
        sent: { createdBy, creationSource },
        stored: { createdBy: "user", creationSource },
        reachedModel: "verbatim",
        note: null,
      })),
    ]);
  });

  test("records T3's note on an (agent, mcp) message without stopping", async () => {
    const t3 = start({ honourAgent: true });
    const { code, io } = await record(t3.url);
    expect(io.stderr).toEqual([]);
    expect(code).toBe(0);
    expect(io.stdout).toContain(
      `consent: dispatchCommand (agent, mcp) reached the model prefixed with ${AGENT_NOTE}`,
    );
    const manifest = JSON.parse(readFileSync(join(OUT(), "manifest.json"), "utf8"));
    expect(manifest.consent[3]).toMatchObject({
      stored: { createdBy: "agent", creationSource: "mcp" },
      reachedModel: "prefixed",
      note: AGENT_NOTE,
    });
  });

  test("stops at a prefixed message the daemon or the web would send, and still cleans up", async () => {
    const t3 = start({ prefix: "[This message is not from the user] " });
    const { code, io } = await record(t3.url);
    expect(code).toBe(1);
    expect(io.stderr).toHaveLength(1);
    expect(io.stderr[0]).toStartWith(
      't3-record: the message sent by launchThread (user, server) reached the model changed: "[This message is not from the user] AF-PROOF-',
    );
    expect(existsSync(OUT())).toBe(false);
    nothingLeft(t3);
  });

  test("asks T3 for a token with only the two orchestration scopes", async () => {
    const t3 = start();
    await record(t3.url);
    const issue = readLog(fakes, "t3").find((argv) => argv[2] === "issue");
    expect(issue).toEqual([
      "auth",
      "session",
      "issue",
      "--scope",
      "orchestration:read",
      "--scope",
      "orchestration:operate",
      "--ttl",
      "1h",
      "--label",
      "agent-flow t3-record",
      "--json",
    ]);
  });

  test("never writes or prints the token", async () => {
    const t3 = start();
    const { io } = await record(t3.url);
    expect([...io.stdout, ...io.stderr].join("\n")).not.toContain(TOKEN);
    const written = [...files(join(home, "fixtures")), ...files(join(home, "work"))];
    expect(written.length).toBeGreaterThan(0);
    for (const path of written) expect(readFileSync(path, "utf8")).not.toContain(TOKEN);
  });

  test("makes the throwaway repo with no user config, signing or hooks", async () => {
    const t3 = start();
    await record(t3.url);
    expect(readLog(fakes, "git")).toEqual([
      ["init", "-q", "-b", "main"],
      ["add", "README.md"],
      [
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
      ],
    ]);
  });

  test("keeps every frame but heartbeats and Acks, and only the throwaway project's rows", async () => {
    const t3 = start();
    await record(t3.url);
    const out = OUT();
    const all = SCENES.flatMap((scene) => lines(join(out, `${scene}.jsonl`)));
    expect(all.some((line) => line.frame._tag === "Pong" || line.frame._tag === "Ack")).toBe(false);
    expect(JSON.stringify(all)).not.toContain(OTHER_THREAD);
    expect(JSON.stringify(all)).not.toContain(OTHER_PROJECT);
    expect(JSON.stringify(all)).not.toContain("/elsewhere");
    // The client did ack each chunk, as Effect RPC needs.
    expect(t3.received.some((frame) => frame._tag === "Ack")).toBe(true);

    const shell = lines(join(out, "shell-subscribe.jsonl"));
    expect(shell[0]).toMatchObject({
      dir: "out",
      frame: {
        _tag: "Request",
        tag: "orchestration.subscribeShell",
        payload: { requestCompletionMarker: true },
      },
    });
    expect(shell[1]?.frame.values).toEqual([
      {
        kind: "snapshot",
        snapshot: {
          schemaVersion: 1,
          snapshotSequence: 100,
          threads: [],
          archivedThreads: [],
          projects: [],
        },
        resolvedRepositoryIdentityRoots: [],
      },
    ]);

    const launch = lines(join(out, "launch-thread.jsonl"));
    expect(launch[0]?.frame).toMatchObject({
      _tag: "Request",
      tag: "orchestration.launchThread",
      payload: {
        modelSelection: { instanceId: "claude-test", model: "claude-test-model" },
        workspaceStrategy: { type: "root" },
        initialMessage: { attachments: [] },
      },
    });
    expect(launch.some((line) => line.frame._tag === "Exit")).toBe(true);
    const rpcError = lines(join(out, "rpc-error.jsonl"));
    expect(rpcError.at(-1)?.frame).toMatchObject({
      _tag: "Exit",
      exit: {
        _tag: "Failure",
        cause: [{ _tag: "Fail", error: { _tag: "OrchestrationV2GetThreadProjectionError" } }],
      },
    });
    const cancelled = lines(join(out, "cancelled-queued.jsonl")).map((line) => line.frame);
    expect(cancelled).toContainEqual(
      expect.objectContaining({
        _tag: "Request",
        payload: expect.objectContaining({ type: "queued-run.cancel" }),
      }),
    );
    const manifest = JSON.parse(readFileSync(join(out, "manifest.json"), "utf8"));
    expect(manifest).toMatchObject({
      t3: "0.1.15",
      orchestrationProtocol: 2,
      scopes: [...SCOPES],
    });
    expect(Object.keys(manifest.threads)).toEqual([
      "launch-thread",
      "permission-prompt",
      "waiting-background",
      "failed-api-error",
      "failed-workspace-missing",
      "cancelled-queued",
    ]);
  });

  test("names what it could not remove", async () => {
    const t3 = start({ failDelete: true });
    const { code, io } = await record(t3.url);
    expect(code).toBe(1);
    expect(io.stderr).toHaveLength(1);
    expect(io.stderr[0]).toStartWith("t3-record: left behind: thread ");
    expect(io.stderr[0]).toContain(
      "(orchestration.dispatchCommand failed: OrchestrationDispatchCommandError: the thread cannot be deleted)",
    );
    expect(io.stderr[0]?.match(/left behind: thread /g)).toHaveLength(6);
  });

  test("deletes a thread it launched that the shell never showed", async () => {
    const t3 = start({ silentApprovalLaunch: true });
    const { code, io } = await record(t3.url, { timeout: "1" });
    expect(code).toBe(1);
    expect(io.stderr).toEqual([
      "t3-record: permission-prompt: no answer to orchestration.launchThread within 1 s",
    ]);
    const silent = String(launches(t3)[1]?.threadId);
    const deletes = sent(t3, "thread.delete").map((frame) => (frame.payload as Obj).threadId);
    expect(deletes).toContain(silent);
    nothingLeft(t3);
  });

  test("counts a launch T3 refused as never made, not left behind", async () => {
    const t3 = start({ failBadModelLaunch: true });
    const { code, io } = await record(t3.url);
    expect(code).toBe(1);
    expect(io.stderr).toEqual([
      "t3-record: failed-api-error: orchestration.launchThread failed: OrchestrationV2ThreadLaunchError: no such model",
    ]);
    expect(io.stdout).toContain(
      "cleanup: 3 threads stopped, archived and deleted; 1 project deleted; 1 launched but never made",
    );
    nothingLeft(t3);
  });

  test("deletes a project it created that the shell never showed", async () => {
    const t3 = start({ hideProject: true });
    const { code, io } = await record(t3.url, { timeout: "1" });
    expect(code).toBe(1);
    expect(io.stderr).toEqual(["t3-record: project-create: no project in the shell within 1 s"]);
    expect(sent(t3, "project.delete")).toHaveLength(1);
    nothingLeft(t3);
  });

  for (const signal of ["SIGINT", "SIGTERM"] as const) {
    test(`on ${signal}, cleans up and revokes, then fails`, async () => {
      const listeners = process.listenerCount(signal);
      const t3 = start({
        onRequest: (frame) => {
          const payload = frame.payload as Obj;
          if (
            frame.tag === "orchestration.launchThread" &&
            payload.runtimeMode === "approval-required"
          ) {
            process.emit(signal, signal);
          }
        },
      });
      const { code, io } = await record(t3.url);
      expect(code).toBe(1);
      expect(io.stderr).toEqual([`t3-record: interrupted by ${signal}`]);
      expect(existsSync(OUT())).toBe(false);
      nothingLeft(t3);
      expect(process.listenerCount(signal)).toBe(listeners);
    });
  }

  test("revokes the token even when cleanup breaks", async () => {
    const t3 = start();
    const io = testIo({ env, cwd: home });
    const breaking: Io = {
      ...io,
      out: (line) => {
        if (line.startsWith("cleanup:")) throw new Error("the terminal went away");
        io.out(line);
      },
    };
    await expect(main(args(t3.url), breaking)).rejects.toThrow("the terminal went away");
    expect(readLog(fakes, "t3")).toContainEqual(["auth", "session", "revoke", SESSION]);
  });

  test("refuses a run that never settles, at the timeout", async () => {
    const t3 = start({ neverSettle: true });
    const { code, io } = await record(t3.url, { timeout: "1" });
    expect(code).toBe(1);
    expect(io.stderr).toEqual(["t3-record: thread-subscribe: no settled first turn within 1 s"]);
    expect(sent(t3, "thread.stop")).toHaveLength(1);
    nothingLeft(t3);
  });

  test("refuses a socket T3 will not open, and revokes the token", async () => {
    const t3 = start();
    const url = t3.url;
    t3.stop();
    const { code, io } = await record(url);
    expect(code).toBe(1);
    expect(io.stderr).toEqual([`t3-record: T3 at ${url} refused the socket`]);
    expect(readLog(fakes, "t3")).toContainEqual(["auth", "session", "revoke", SESSION]);
  });

  test("gives up on a handshake that never ends, and revokes the token", async () => {
    // Accepts the TCP connection and never answers the upgrade.
    const listener = Bun.listen({
      hostname: "127.0.0.1",
      port: 0,
      socket: { data: () => undefined },
    });
    stops.push(() => listener.stop(true));
    const url = `ws://127.0.0.1:${listener.port}/ws`;
    const { code, io } = await record(url, { timeout: "1" });
    expect(code).toBe(1);
    expect(io.stderr).toEqual([`t3-record: T3 at ${url} did not open the socket within 1 s`]);
    expect(readLog(fakes, "t3")).toContainEqual(["auth", "session", "revoke", SESSION]);
  });

  test("refuses a token carrying more than the two scopes, and revokes it", async () => {
    writeScript(fakes, "t3", { answers: t3Answers({ scopes: [...SCOPES, "settings:write"] }) });
    const { code, io } = await record("ws://127.0.0.1:9/ws");
    expect(code).toBe(1);
    expect(io.stderr).toEqual([
      "t3-record: the issued token carries orchestration:operate, orchestration:read, settings:write, not only orchestration:read, orchestration:operate",
    ]);
    expect(readLog(fakes, "t3")).toContainEqual(["auth", "session", "revoke", SESSION]);
  });

  test("names a session whose revoke failed", async () => {
    writeScript(fakes, "t3", {
      answers: t3Answers({
        scopes: [...SCOPES, "settings:write"],
        revoke: { argv: ["auth", "session", "revoke", SESSION], fail: "t3: the server is down" },
      }),
    });
    const { code, io } = await record("ws://127.0.0.1:9/ws");
    expect(code).toBe(1);
    expect(io.stderr).toEqual([
      `t3-record: the issued token carries orchestration:operate, orchestration:read, settings:write, not only orchestration:read, orchestration:operate; left behind: session ${SESSION} (t3: exited 1: t3: the server is down)`,
    ]);
  });

  test("names a session T3 still lists after the revoke", async () => {
    const t3 = start();
    writeScript(fakes, "t3", {
      answers: t3Answers({ listed: `[{"sessionId":"${SESSION}"}]\n` }),
    });
    const { code, io } = await record(t3.url);
    expect(code).toBe(1);
    expect(io.stderr).toEqual([`t3-record: left behind: session ${SESSION}`]);
  });

  test("refuses an --out that does not name the running T3", async () => {
    writeScript(fakes, "t3", { answers: t3Answers({ version: "0.1.16" }) });
    const { code, io } = await record("ws://127.0.0.1:9/ws");
    expect(code).toBe(1);
    expect(io.stderr).toEqual(["t3-record: T3 is v0.1.16, but --out is t3-0.1.15"]);
    expect(readLog(fakes, "t3")).toEqual([["--version"]]);
  });

  test("refuses a work dir that is not empty", async () => {
    mkdirSync(join(home, "work"));
    writeFileSync(join(home, "work", "left"), "");
    const { code, io } = await record("ws://127.0.0.1:9/ws");
    expect(code).toBe(1);
    expect(io.stderr).toEqual([`t3-record: --work ${join(home, "work")} is not empty`]);
  });

  test("refuses a repo whose Claude transcripts already exist: it removes only its own", async () => {
    const folder = transcriptFolder(home, join(home, "work", "repo"));
    mkdirSync(folder, { recursive: true });
    writeFileSync(join(folder, "earlier.jsonl"), "{}\n");
    const { code, io } = await record("ws://127.0.0.1:9/ws");
    expect(code).toBe(1);
    expect(io.stderr).toEqual([`t3-record: ${folder} already exists`]);
    expect(readdirSync(folder)).toEqual(["earlier.jsonl"]);
  });

  test("turns a failing program into one line", async () => {
    writeScript(fakes, "t3", { fail: "t3: cannot reach the server" });
    const { code, io } = await record("ws://127.0.0.1:9/ws");
    expect(code).toBe(1);
    expect(io.stderr).toEqual(["t3-record: t3: exited 1: t3: cannot reach the server"]);
  });

  test("refuses to start without HOME", async () => {
    const io = testIo({ env: { ...env, HOME: undefined }, cwd: home });
    expect(await main(args("ws://x/ws"), io)).toBe(2);
    expect(io.stderr).toEqual([
      "t3-record: HOME is not set (the proof reads Claude's transcripts under it)",
    ]);
    expect(readLog(fakes, "t3")).toEqual([]);
  });

  test("prints its usage on bad arguments", async () => {
    for (const argv of [
      [],
      ["--url", "http://x/ws"],
      args("ws://x/ws").slice(0, 8),
      [...args("ws://x/ws"), "--extra", "1"],
      args("ws://x/ws", { timeout: "0" }),
    ]) {
      const io = testIo({ env, cwd: home });
      expect(await main(argv, io)).toBe(2);
      expect(io.stderr).toHaveLength(1);
      expect(io.stderr[0]).toStartWith("t3-record: usage: bun scripts/t3-record.ts --url <ws url>");
    }
  });
});
