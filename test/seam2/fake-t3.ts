// The fake T3 for Seam 2 (RCH-7; ownership decision O13): a WebSocket server
// on loopback that replays frames recorded from a real T3 0.1.15
// (`crates/t3/fixtures/t3-0.1.15/`), and records every frame it receives. A
// port of Seam 1's `crates/cli/tests/seam1/fake_t3.rs` (its tape and its
// scripting controls; the verification responder stays in Seam 1, where the
// Harness verification is proven), so the page tickets can put T3 in the
// liveness, Main down and provider-mark states they assert.
//
// The tape. The fake is started with scenes, whose frames join into one tape
// it plays in order:
// - an `in` frame (T3's) is sent to the client, its `requestId` rewritten to
//   the id the client used; a frame of a stream the client never opened is
//   skipped;
// - an `out` Request (the recorded client's) waits for the client's own
//   Request with the same `tag`, and binds the recorded id to the client's;
//   an `out` Interrupt waits for the client's Interrupt of that stream.
//
// Acks. After each Chunk the tape waits for the client's
// `{"_tag":"Ack","requestId"}`. A client `{"_tag":"Ping"}` gets a
// `{"_tag":"Pong"}`. One client at a time (a new connection takes over); a
// client that reconnects resumes the tape with new ids.
//
// The descriptor. `GET /.well-known/t3/environment` answers 200 with the
// Environment id (`options.environment`, default FAKE_T3_ENVIRONMENT), label
// `fake-t3` and version `0.1.15`, as Seam 1's fake does, so the daemon builds
// "Open in T3" links; every other GET answers 426.
//
// The controls (the same as Seam 1's):
// - `stopAnswering()` / `answerAgain()`: T3 down. The client's socket is
//   dropped and every new connection is closed before its handshake (Main
//   down, ADR 0030).
// - `dropClient()`: the socket drops once; the next connection resumes the tape.
// - `setThread`, `setArchivedThread`, `removeThread`: a thread's state, pushed
//   on the client's shell stream (`thread.updated` or `thread.removed`); pushed
//   before the client subscribed, it waits for the subscription. A row comes
//   from a recorded scene (`threadRow`), changed with `withFields`.
// - `setProject`, `removeProject` (ticket 15, ADR 0043): a project's row,
//   pushed on the client's shell stream as `project.updated` (added or
//   changed) or `project.removed`. A row comes from `projectRow`, changed with
//   `withFields`. The shell's five projects, one of each Project mark (an
//   image, a Lucide icon, an emoji, a monogram, none), are the synthetic scene
//   `synthetic-projects`, which the fixture plays after `shell-subscribe`, as
//   Seam 1's fake serves them.
// - `replay(frames)`: frames join the end of the tape (`loadFrames`).
// - `setAsset(root, asset)` (ticket 25, ADR 0043): the icon T3 finds in a
//   Project's workspace root. The fake answers every `assets.createUrl` on
//   the resource `project-favicon` itself, from the synthetic scenes
//   `synthetic-asset-url` (an icon: `/api/assets/<token>/v<hash>-<name>`) and
//   `synthetic-asset-missing` (none: T3's missing marker), and serves
//   `GET /api/assets/<token>/<name>`: the bytes, a 500 (`serve: "fail"`), or
//   no answer at all (`serve: "hang"`). `assetGets()` lists each GET taken.
//   Atlas's root holds `ATLAS_ICON` (a 1 px PNG) from the start; every other
//   root holds none.
// - `setPlatformMachine(kind)`, `setEnvironmentIcon(kind)` (ticket 27, ADR
//   0050): the Machine kind of T3's machine, as Seam 1's fake has it. The
//   fake answers every `subscribeServerConfig` itself with a `snapshot` from
//   the synthetic scene `synthetic-server-config`, carrying the platform's
//   machine and the Settings icon as they are now (neither, from the start);
//   a Settings icon set while the client's config stream is open is pushed
//   on it as `settingsUpdated` (`synthetic-settings-updated`). The platform's
//   machine shows at the next connection's snapshot.

import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { createServer, type IncomingMessage, type Server } from "node:http";
import type { AddressInfo, Socket } from "node:net";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

/** A recorded frame's JSON. */
// biome-ignore lint/suspicious/noExplicitAny: frames are arbitrary recorded JSON, read by field.
export type Frame = Record<string, any>;

/** Who sent a recorded frame: the recorded client (`out`) or T3 (`in`). */
export type Dir = "out" | "in";

/** One frame of a tape. */
export interface TapeFrame {
  dir: Dir;
  frame: Frame;
}

/** The recorded frames of T3 0.1.15. */
export const FRAMES_DIR = fileURLToPath(
  new URL("../../crates/t3/fixtures/t3-0.1.15/", import.meta.url),
);

/** One scene's frames, in order, from `<FRAMES_DIR>/<name>.jsonl`. */
export function scene(name: string): TapeFrame[] {
  return parseFrames(readFileSync(join(FRAMES_DIR, `${name}.jsonl`), "utf8"), name);
}

/** A frame file's frames (the recorded format, one `{"dir","frame"}` row per line). */
export function loadFrames(path: string): TapeFrame[] {
  return parseFrames(readFileSync(path, "utf8"), path);
}

/** Frames in the recorded format. */
export function parseFrames(text: string, name: string): TapeFrame[] {
  return text
    .split("\n")
    .filter((line) => line.trim() !== "")
    .map((line) => {
      const row = JSON.parse(line) as { dir: unknown; frame: Frame };
      if (row.dir !== "out" && row.dir !== "in") {
        throw new Error(`scene ${name}: a frame's dir is ${JSON.stringify(row.dir)}`);
      }
      return { dir: row.dir, frame: row.frame };
    });
}

/** The last `thread.updated` thread of `sceneName` (of the thread `thread`, when given). */
export function threadRow(sceneName: string, thread?: string): Frame {
  const rows = scene(sceneName)
    .filter(({ dir, frame }) => dir === "in" && frame._tag === "Chunk")
    .flatMap(({ frame }) => (Array.isArray(frame.values) ? (frame.values as Frame[]) : []))
    .filter((value) => value.kind === "thread.updated")
    .map((value) => value.thread as Frame)
    .filter((row) => thread === undefined || row.id === thread);
  const row = rows.at(-1);
  if (row === undefined) throw new Error(`scene ${sceneName} shows no such thread`);
  return row;
}

/** The first shell item of `kind` in scene `sceneName`. */
function recordedItem(sceneName: string, kind: string): Frame {
  const item = scene(sceneName)
    .filter(({ dir, frame }) => dir === "in" && frame._tag === "Chunk")
    .flatMap(({ frame }) => (Array.isArray(frame.values) ? (frame.values as Frame[]) : []))
    .find((value) => value.kind === kind);
  if (item === undefined) throw new Error(`scene ${sceneName} holds no ${kind} item`);
  return item;
}

/**
 * A project row of T3's shell: the recorded one (`project-create`'s
 * snapshot), its id and workspace root replaced, titled by the root's
 * folder, as Seam 1's `project_row`.
 */
export function projectRow(id: string, root: string): Frame {
  const projects = recordedItem("project-create", "snapshot").snapshot.projects as Frame[];
  const row = { ...(projects[0] as Frame) };
  return { ...row, id, workspaceRoot: root, title: root.split("/").at(-1) ?? root };
}

/** `row` with these fields set. */
export function withFields(row: Frame, fields: Frame): Frame {
  return { ...row, ...fields };
}

/** An icon T3 finds in a Project's workspace root (`setAsset`). */
export interface Asset {
  /** The file's own name (`favicon.png`). */
  name: string;
  /** The bytes. */
  bytes: Buffer;
  /** The hash T3 puts in the URL's file name, `v<hash>-<name>`; the bytes' sha256 by default. */
  hash?: string;
  /** How its GET answers: the bytes (default), a 500, or never. */
  serve?: "bytes" | "fail" | "hang";
}

/** One `GET /api/assets/…` the fake took. */
export interface AssetGet {
  /** The request's path. */
  path: string;
  /** Its `Authorization` header, when sent. */
  authorization: string | undefined;
}

/** `synthetic-projects`' Atlas's root: no explicit icon, and an image T3 finds there. */
export const ATLAS_ROOT = "/srv/t3-fixture/atlas";

/** The icon Atlas's root holds from the start: a 1 px PNG. */
export const ATLAS_ICON: Asset = {
  name: "favicon.png",
  bytes: Buffer.from(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
    "base64",
  ),
};

/** An asset's hash, as T3 names it: the given one, or its bytes' sha256 hex. */
export function assetHash(asset: Asset): string {
  return asset.hash ?? createHash("sha256").update(asset.bytes).digest("hex");
}

/** What a client's opening handshake carried. */
export interface Handshake {
  /** The request's path and query, `/ws?orchestrationProtocol=2`. */
  path: string;
  /** The `Authorization` header, when sent. */
  authorization: string | undefined;
}

/** A running fake T3. */
export interface FakeT3 {
  /** `ws://127.0.0.1:<port>/ws`: what the Instance config names as `t3_address`. */
  url: string;
  /** Every frame received, in order. */
  received(): Frame[];
  /** Every Request received with this `tag`. */
  requestsOf(tag: string): Frame[];
  /** Every frame sent, in order. */
  sent(): Frame[];
  /** Every handshake, in order. */
  handshakes(): Handshake[];
  /** How many connections were attempted. */
  connections(): number;
  /** Waits until `done` holds of the frames received, or throws naming `what`. */
  waitFor(what: string, done: (received: Frame[]) => boolean, timeoutMs?: number): Promise<void>;
  stopAnswering(): void;
  answerAgain(): void;
  dropClient(): void;
  setThread(thread: Frame): void;
  setArchivedThread(thread: Frame): void;
  removeThread(thread: string): void;
  setProject(project: Frame): void;
  removeProject(project: string): void;
  replay(frames: TapeFrame[]): void;
  /** T3 finds `asset` in `root` from now on (`undefined`: no icon there). */
  setAsset(root: string, asset: Asset | undefined): void;
  /** Every `GET /api/assets/…` taken, in order. */
  assetGets(): AssetGet[];
  /** The machine T3 detected for its platform, from the next config snapshot on. */
  setPlatformMachine(kind: string | undefined): void;
  /**
   * The Icon set in T3's Settings: pushed on the open config stream, and in
   * every later snapshot.
   */
  setEnvironmentIcon(kind: string | undefined): void;
  close(): Promise<void>;
}

/** One connected client. */
interface Client {
  socket: Socket;
  ids: Map<string, string>;
  inbox: Frame[];
  awaitingAck: string | undefined;
  shell: string | undefined;
  /** The client's config stream, once it subscribed. */
  config: string | undefined;
}

/** The WebSocket handshake's GUID (RFC 6455). */
const WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/** Starts a fake T3 playing these scenes. */
/** The Environment id the fake's descriptor names when a test names none. */
export const FAKE_T3_ENVIRONMENT = "env-fake-t3";

/** The descriptor's path (`crates/t3/src/environment.rs`'s DESCRIPTOR_PATH). */
const DESCRIPTOR_PATH = "/.well-known/t3/environment";

/** How a test wants the fake. */
export interface FakeT3Options {
  /** The Environment id its descriptor names (default FAKE_T3_ENVIRONMENT). */
  environment?: string;
}

export async function startFakeT3(
  scenes: string[] = [],
  options: FakeT3Options = {},
): Promise<FakeT3> {
  const environment = options.environment ?? FAKE_T3_ENVIRONMENT;
  const tape: TapeFrame[] = scenes.flatMap((name) => scene(name));
  const received: Frame[] = [];
  const sent: Frame[] = [];
  const handshakes: Handshake[] = [];
  const pushes: Frame[] = [];
  let connections = 0;
  let answering = true;
  let cursor = 0;
  let sequence = 0;
  let client: Client | undefined;
  const assets = new Map<string, Asset>([[ATLAS_ROOT, ATLAS_ICON]]);
  const tokens = new Map<string, string>();
  const assetGets: AssetGet[] = [];
  let platformMachine: string | undefined;
  let environmentIcon: string | undefined;

  const send = (target: Client, frame: Frame): void => {
    target.socket.write(encodeFrame(0x1, Buffer.from(JSON.stringify(frame))));
    sent.push(frame);
  };

  const drop = (target: Client): void => {
    target.socket.destroy();
    if (client === target) client = undefined;
  };

  const step = (): void => {
    const target = client;
    if (target === undefined) return;
    if (target.shell !== undefined) {
      for (let item = pushes.shift(); item !== undefined; item = pushes.shift()) {
        send(target, { _tag: "Chunk", requestId: target.shell, values: [item] });
      }
    }
    while (target.awaitingAck === undefined && cursor < tape.length) {
      const entry = tape[cursor];
      if (entry === undefined) break;
      if (entry.dir === "in") {
        cursor++;
        const frame = rewrite(entry.frame, target.ids);
        if (frame === undefined) continue;
        send(target, frame);
        if (frame._tag === "Chunk") target.awaitingAck = frame.requestId as string;
        continue;
      }
      if (entry.frame._tag === "Request") {
        const at = target.inbox.findIndex(
          (mine) => mine._tag === "Request" && mine.tag === entry.frame.tag,
        );
        if (at < 0) break;
        const [mine] = target.inbox.splice(at, 1);
        if (typeof entry.frame.id === "string" && typeof mine?.id === "string") {
          target.ids.set(entry.frame.id, mine.id);
        }
        cursor++;
      } else if (entry.frame._tag === "Interrupt") {
        const stream = target.ids.get(entry.frame.requestId as string);
        const at = target.inbox.findIndex(
          (mine) => mine._tag === "Interrupt" && mine.requestId === stream,
        );
        if (at < 0) break;
        target.inbox.splice(at, 1);
        cursor++;
      } else {
        cursor++;
      }
    }
  };

  const onFrame = (target: Client, frame: Frame): void => {
    received.push(frame);
    switch (frame._tag) {
      case "Ping":
        send(target, { _tag: "Pong" });
        break;
      case "Pong":
        break;
      case "Ack":
        if (target.awaitingAck === frame.requestId) target.awaitingAck = undefined;
        break;
      default:
        if (frame._tag === "Request" && frame.tag === "assets.createUrl") {
          send(target, { _tag: "Exit", requestId: frame.id, exit: assetUrl(frame) });
          break;
        }
        if (frame._tag === "Request" && frame.tag === "subscribeServerConfig") {
          target.config = frame.id as string;
          const snapshot = configSnapshot(platformMachine, environmentIcon);
          send(target, { _tag: "Chunk", requestId: frame.id, values: [snapshot] });
          break;
        }
        if (frame._tag === "Request" && frame.tag === "orchestration.subscribeShell") {
          target.shell = frame.id as string;
        }
        target.inbox.push(frame);
    }
    step();
  };

  // `assets.createUrl`'s answer for the request's root: its icon's signed
  // URL, or T3's missing marker.
  const assetUrl = (request: Frame): Frame => {
    sequence++;
    const token = `tok${900_000 + sequence}`;
    const root = String(request.payload?.resource?.cwd ?? "");
    const asset = assets.get(root);
    if (asset === undefined) {
      const value = recordedValue("synthetic-asset-missing");
      return {
        _tag: "Success",
        value: { ...value, relativeUrl: `/api/assets/${token}/project-favicon-missing` },
      };
    }
    tokens.set(token, root);
    const value = recordedValue("synthetic-asset-url");
    const name = encodeURIComponent(`v${assetHash(asset)}-${asset.name}`);
    return { _tag: "Success", value: { ...value, relativeUrl: `/api/assets/${token}/${name}` } };
  };

  const server: Server = createServer((request, response) => {
    // T3's Environment descriptor, as Seam 1's fake answers it: what every
    // "Open in T3" link is built from. While T3 does not answer, it is closed
    // like any other connection. Every other GET wants a WebSocket.
    if (request.method === "GET" && request.url === DESCRIPTOR_PATH) {
      if (!answering) {
        request.socket.destroy();
        return;
      }
      const body = JSON.stringify({
        environmentId: environment,
        label: "fake-t3",
        serverVersion: "0.1.15",
      });
      response.writeHead(200, {
        "content-type": "application/json",
        "content-length": Buffer.byteLength(body),
        connection: "close",
      });
      response.end(body);
      return;
    }
    // T3's signed asset URLs (ticket 25): the path is the credential.
    if (request.method === "GET" && request.url?.startsWith(ASSETS_PATH)) {
      if (!answering) {
        request.socket.destroy();
        return;
      }
      const path = request.url;
      assetGets.push({ path, authorization: request.headers.authorization });
      const token = path.slice(ASSETS_PATH.length).split("/")[0] ?? "";
      const root = tokens.get(token);
      const asset = root === undefined ? undefined : assets.get(root);
      if (asset === undefined) {
        response.writeHead(404, { "content-length": 0 });
        response.end();
      } else if (asset.serve === "hang") {
        // No answer: the daemon's outbound timeout ends it.
      } else if (asset.serve === "fail") {
        response.writeHead(500, { "content-length": 0 });
        response.end();
      } else {
        response.writeHead(200, { "content-length": asset.bytes.length });
        response.end(asset.bytes);
      }
      return;
    }
    response.writeHead(426);
    response.end();
  });
  server.on("upgrade", (request: IncomingMessage, socket: Socket) => {
    connections++;
    const key = request.headers["sec-websocket-key"];
    if (!answering || typeof key !== "string") {
      socket.destroy();
      return;
    }
    // One client at a time: a new connection takes over from the old one.
    if (client !== undefined) drop(client);
    handshakes.push({ path: request.url ?? "", authorization: request.headers.authorization });
    const accept = createHash("sha1").update(`${key}${WS_GUID}`).digest("base64");
    socket.write(
      "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" +
        `Sec-WebSocket-Accept: ${accept}\r\n\r\n`,
    );
    const mine: Client = {
      socket,
      ids: new Map(),
      inbox: [],
      awaitingAck: undefined,
      shell: undefined,
      config: undefined,
    };
    client = mine;
    const reader = frameReader((opcode, payload) => {
      if (opcode === 0x8) {
        drop(mine);
      } else if (opcode === 0x9) {
        socket.write(encodeFrame(0xa, payload));
      } else if (opcode === 0x1) {
        let frame: Frame;
        try {
          frame = JSON.parse(payload.toString("utf8")) as Frame;
        } catch {
          return;
        }
        onFrame(mine, frame);
      }
    });
    socket.on("data", reader);
    socket.on("close", () => {
      if (client === mine) client = undefined;
    });
    socket.on("error", () => drop(mine));
  });
  await new Promise<void>((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => resolve());
  });
  const { port } = server.address() as AddressInfo;

  const pushThread = (location: string, thread: Frame): void => {
    sequence++;
    pushes.push({ kind: "thread.updated", sequence: 900_000 + sequence, location, thread });
    step();
  };

  return {
    url: `ws://127.0.0.1:${port}/ws`,
    received: () => [...received],
    requestsOf: (tag) => received.filter((frame) => frame._tag === "Request" && frame.tag === tag),
    sent: () => [...sent],
    handshakes: () => [...handshakes],
    connections: () => connections,
    async waitFor(what, done, timeoutMs = 15_000) {
      const deadline = Date.now() + timeoutMs;
      while (!done([...received])) {
        if (Date.now() > deadline) {
          throw new Error(`the fake T3 never saw ${what} within ${timeoutMs} ms`);
        }
        await new Promise((resolve) => setTimeout(resolve, 10));
      }
    },
    stopAnswering() {
      answering = false;
      if (client !== undefined) drop(client);
    },
    answerAgain() {
      answering = true;
    },
    dropClient() {
      if (client !== undefined) drop(client);
    },
    setThread: (thread) => pushThread("active", thread),
    setArchivedThread: (thread) => pushThread("archive", thread),
    removeThread(thread) {
      sequence++;
      pushes.push({
        kind: "thread.removed",
        sequence: 900_000 + sequence,
        location: "active",
        threadId: thread,
      });
      step();
    },
    setProject(project) {
      sequence++;
      pushes.push({ kind: "project.updated", sequence: 900_000 + sequence, project });
      step();
    },
    removeProject(project) {
      sequence++;
      pushes.push({ kind: "project.removed", sequence: 900_000 + sequence, projectId: project });
      step();
    },
    replay(frames) {
      tape.push(...frames);
      step();
    },
    setAsset(root, asset) {
      if (asset === undefined) assets.delete(root);
      else assets.set(root, asset);
    },
    assetGets: () => [...assetGets],
    setPlatformMachine(kind) {
      platformMachine = kind;
    },
    setEnvironmentIcon(kind) {
      environmentIcon = kind;
      const target = client;
      if (target?.config === undefined) return;
      send(target, { _tag: "Chunk", requestId: target.config, values: [settingsUpdated(kind)] });
    },
    close: () =>
      new Promise((resolve) => {
        if (client !== undefined) drop(client);
        server.closeAllConnections();
        server.close(() => resolve());
      }),
  };
}

/** The first item of a scene's first chunk. */
function firstItem(sceneName: string): Frame {
  const chunk = scene(sceneName).find(({ dir, frame }) => dir === "in" && frame._tag === "Chunk");
  const item = (chunk?.frame.values as Frame[] | undefined)?.[0];
  if (item === undefined) throw new Error(`scene ${sceneName} holds no chunk`);
  return item;
}

/**
 * A config `snapshot` (`synthetic-server-config`), its platform's machine and
 * Settings icon these.
 */
export function configSnapshot(machine: string | undefined, icon: string | undefined): Frame {
  const item = structuredClone(firstItem("synthetic-server-config"));
  const platform = item.config.environment.platform as Frame;
  if (machine === undefined) delete platform.machine;
  else platform.machine = machine;
  item.config.settings.environmentIcon = icon ?? null;
  return item;
}

/** A `settingsUpdated` item (`synthetic-settings-updated`), its Settings icon this. */
export function settingsUpdated(icon: string | undefined): Frame {
  const item = structuredClone(firstItem("synthetic-settings-updated"));
  item.payload.settings.environmentIcon = icon ?? null;
  return item;
}

/** The path T3's signed asset URLs sit under. */
const ASSETS_PATH = "/api/assets/";

/** The recorded `Exit` value of a scene's first answer. */
function recordedValue(sceneName: string): Frame {
  const exit = scene(sceneName).find(({ dir, frame }) => dir === "in" && frame._tag === "Exit");
  if (exit === undefined) throw new Error(`scene ${sceneName} holds an answer`);
  return exit.frame.exit.value as Frame;
}

/** A recorded frame with its `requestId` rewritten to the client's; skipped when unbound. */
function rewrite(frame: Frame, ids: Map<string, string>): Frame | undefined {
  if (typeof frame.requestId !== "string") return frame;
  const mine = ids.get(frame.requestId);
  return mine === undefined ? undefined : { ...frame, requestId: mine };
}

/** One unmasked server frame (RFC 6455), FIN set. */
function encodeFrame(opcode: number, payload: Buffer): Buffer {
  const length = payload.length;
  let head: Buffer;
  if (length < 126) {
    head = Buffer.from([0x80 | opcode, length]);
  } else if (length < 65_536) {
    head = Buffer.alloc(4);
    head[0] = 0x80 | opcode;
    head[1] = 126;
    head.writeUInt16BE(length, 2);
  } else {
    head = Buffer.alloc(10);
    head[0] = 0x80 | opcode;
    head[1] = 127;
    head.writeBigUInt64BE(BigInt(length), 2);
  }
  return Buffer.concat([head, payload]);
}

/** A reader of a client's masked frames, joining fragments; calls `onMessage` per message. */
function frameReader(
  onMessage: (opcode: number, payload: Buffer) => void,
): (chunk: Buffer) => void {
  let buffered = Buffer.alloc(0);
  let fragments: Buffer[] = [];
  let fragmentOpcode = 0;
  return (chunk) => {
    buffered = Buffer.concat([buffered, chunk]);
    for (;;) {
      if (buffered.length < 2) return;
      const first = buffered[0] ?? 0;
      const second = buffered[1] ?? 0;
      let length = second & 0x7f;
      let offset = 2;
      if (length === 126) {
        if (buffered.length < 4) return;
        length = buffered.readUInt16BE(2);
        offset = 4;
      } else if (length === 127) {
        if (buffered.length < 10) return;
        length = Number(buffered.readBigUInt64BE(2));
        offset = 10;
      }
      const masked = (second & 0x80) !== 0;
      const maskEnd = offset + (masked ? 4 : 0);
      if (buffered.length < maskEnd + length) return;
      const payload = Buffer.from(buffered.subarray(maskEnd, maskEnd + length));
      if (masked) {
        for (let i = 0; i < payload.length; i++) {
          payload[i] = (payload[i] ?? 0) ^ (buffered[offset + (i % 4)] ?? 0);
        }
      }
      buffered = buffered.subarray(maskEnd + length);
      const fin = (first & 0x80) !== 0;
      const opcode = first & 0x0f;
      if (opcode >= 0x8) {
        onMessage(opcode, payload);
      } else if (opcode !== 0 && fin) {
        onMessage(opcode, payload);
      } else {
        if (opcode !== 0) fragmentOpcode = opcode;
        fragments.push(payload);
        if (fin) {
          onMessage(fragmentOpcode, Buffer.concat(fragments));
          fragments = [];
        }
      }
    }
  };
}
