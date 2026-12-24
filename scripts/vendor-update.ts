// The vendor update: the only writer of vendor/mattpocock-skills/ (VND-1 to
// VND-4; ADR 0037, 0039, 0040).
//
// Usage: bun run vendor:update <full commit sha>
//        bun scripts/vendor-update.ts --verify          (sweep step 6, RS-15)
//
// <commit> fetches https://github.com/mattpocock/skills.git at that exact
// commit with `git`, never a branch or a tag, into a temp dir under $TMPDIR.
// (The tests point that URL at a local fixture repo with git's own
// `url.<path>.insteadOf`, given in the environment.)
// It refuses unless the upstream LICENSE is MIT, finds each skill in
// `VENDORED` as `skills/<area>/<skill>/` holding a SKILL.md, refuses unless
// every file there is a regular file checked out byte for byte as its blob
// (no symlink, no submodule, no .gitattributes rewrite), and only then
// writes, under the working directory:
//   - vendor/mattpocock-skills/<skill>/, each folder copied whole and
//     verbatim, the old tree removed first;
//   - vendor/mattpocock-skills.lock.json: the repo, the commit and every
//     vendored file's sha256;
//   - the marked mattpocock/skills section of NOTICE, from that LICENSE (the
//     rest of NOTICE is kept byte for byte).
// It never commits or pushes: the PR is the review.
//
// --verify reads the lock and the vendored tree, writes nothing, and fails on
// any changed, extra or missing file, on anything there that is not a regular
// file or a folder, and on a lock of another repo.

import { createHash } from "node:crypto";
import {
  cpSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { run } from "./lib/exec.ts";
import { type Io, runMain } from "./lib/io.ts";

/** The ten Vendored skills (ADR 0037). */
export const VENDORED: readonly string[] = [
  "wayfinder",
  "to-spec",
  "to-tickets",
  "grilling",
  "domain-modeling",
  "codebase-design",
  "research",
  "prototype",
  "tdd",
  "code-review",
];

const UPSTREAM = "https://github.com/mattpocock/skills.git";
const VENDOR = "vendor/mattpocock-skills";
const LOCK = "vendor/mattpocock-skills.lock.json";
const NOTICE = "NOTICE";
/** The lines that mark the Matt Pocock section of NOTICE, the only part the script rewrites. */
export const BEGIN =
  "==== BEGIN mattpocock/skills (written by bun run vendor:update; do not edit) ====";
export const END = "==== END mattpocock/skills ====";
const USAGE = "vendor-update: usage: bun scripts/vendor-update.ts <full commit sha> | --verify";
const FULL_SHA = /^[0-9a-f]{40}$/;
const SHA256 = /^[0-9a-f]{64}$/;
/** git tree modes of a regular file: plain and executable. */
const REGULAR_MODES = new Set(["100644", "100755"]);
const FETCH_TIMEOUT_MS = 120_000;
const GIT_TIMEOUT_MS = 30_000;

/** The MIT License's text after its title and copyright lines, whitespace collapsed. */
const MIT_GRANT = [
  "Permission is hereby granted, free of charge, to any person obtaining a copy of this",
  'software and associated documentation files (the "Software"), to deal in the Software',
  "without restriction, including without limitation the rights to use, copy, modify, merge,",
  "publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons",
  "to whom the Software is furnished to do so, subject to the following conditions:",
  "The above copyright notice and this permission notice shall be included in all copies or",
  "substantial portions of the Software.",
  'THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED,',
  "INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR",
  "PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE",
  "FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR",
  "OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER",
  "DEALINGS IN THE SOFTWARE.",
].join(" ");

/** vendor/mattpocock-skills.lock.json. */
interface Lock {
  repo: string;
  commit: string;
  /** Path under vendor/mattpocock-skills/ → sha256 (hex), sorted by path. */
  files: Record<string, string>;
}

/** A refusal: its message is the one stderr line after `vendor-update: `. */
class Refusal extends Error {}

export async function main(argv: string[], io: Io): Promise<number> {
  const [arg, ...rest] = argv;
  if (arg === undefined || rest.length > 0 || (arg !== "--verify" && !FULL_SHA.test(arg))) {
    io.err(USAGE);
    return 2;
  }
  try {
    io.out(arg === "--verify" ? verify(io.cwd) : await update(arg, io));
    return 0;
  } catch (error) {
    if (!(error instanceof Refusal)) throw error;
    io.err(`vendor-update: ${error.message}`);
    return 1;
  }
}

// --- vendor-update <commit> ------------------------------------------------

async function update(commit: string, io: Io): Promise<string> {
  const noticeWith = noticeTemplate(io.cwd);
  const work = mkdtempSync(join(io.env.TMPDIR || "/tmp", "vendor-update-"));
  try {
    const checkout = join(work, "checkout");
    const git = gitIn(checkout, io);
    await fetchCommit(git, checkout, commit);

    const licensePath = join(checkout, "LICENSE");
    const license = existsSync(licensePath) ? readFileSync(licensePath, "utf8") : "";
    if (!isMit(license)) throw new Refusal(`the LICENSE at ${commit} is not MIT`);
    const sources = VENDORED.map((skill) => [skill, skillFolder(checkout, skill, commit)] as const);
    await refuseUnlessVerbatim(
      git,
      checkout,
      commit,
      sources.map(([, folder]) => folder),
    );

    const target = join(io.cwd, VENDOR);
    rmSync(target, { recursive: true, force: true });
    mkdirSync(target, { recursive: true });
    for (const [skill, folder] of sources) {
      cpSync(join(checkout, folder), join(target, skill), { recursive: true });
    }

    const lock: Lock = { repo: UPSTREAM, commit, files: hashes(io.cwd) };
    writeFileSync(join(io.cwd, LOCK), `${JSON.stringify(lock, null, 2)}\n`);
    writeFileSync(join(io.cwd, NOTICE), noticeWith(sectionBody(commit, license)));
    const count = Object.keys(lock.files).length;
    return `vendored ${VENDORED.length} skills, ${count} files, at ${commit}`;
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

/** Runs git with `args`; its stdout, or a Refusal with run's one line. */
type Git = (args: string[], timeoutMs?: number) => Promise<string>;

/** git with io's env, never prompting; `-C <dir>` once `dir` exists. */
function gitIn(dir: string, io: Io): Git {
  const env = { ...io.env, GIT_TERMINAL_PROMPT: "0" };
  return async (args, timeoutMs = GIT_TIMEOUT_MS) => {
    const argv = args[0] === "init" ? args : ["-C", dir, ...args];
    const outcome = await run({ program: "git", args: argv, env, timeoutMs });
    if (!outcome.ok) throw new Refusal(outcome.line);
    return outcome.stdout;
  };
}

/** Fetches exactly `commit` of UPSTREAM into `dir` and checks it out, bytes as committed. */
async function fetchCommit(git: Git, dir: string, commit: string): Promise<void> {
  await git(["init", "-q", dir]);
  await git(["fetch", "-q", "--depth", "1", "--no-tags", UPSTREAM, commit], FETCH_TIMEOUT_MS);
  await git([
    "-c",
    "core.autocrlf=false",
    "-c",
    "core.symlinks=false",
    "checkout",
    "-q",
    "--detach",
    "FETCH_HEAD",
  ]);
  const head = (await git(["rev-parse", "HEAD"])).trim();
  if (head !== commit) throw new Refusal(`git checked out ${head}, not ${commit}`);
}

/** True when `text` is the MIT License: its title, a copyright line, then the grant word for word. */
function isMit(text: string): boolean {
  const lines = text.split("\n").map((line) => line.trim());
  const body = lines.filter((line) => line !== "");
  const [title, ...rest] = body;
  if (title !== "MIT License" && title !== "The MIT License (MIT)") return false;
  const grantAt = rest.findIndex((line) => !line.startsWith("Copyright"));
  if (grantAt < 1) return false;
  return rest.slice(grantAt).join(" ").replace(/\s+/g, " ") === MIT_GRANT;
}

/** The one `skills/<area>/<skill>` folder holding a SKILL.md, relative to the checkout. */
function skillFolder(checkout: string, skill: string, commit: string): string {
  const found = [...new Bun.Glob(`skills/*/${skill}/SKILL.md`).scanSync({ cwd: checkout })];
  if (found.length === 0) {
    throw new Refusal(`no skill folder skills/*/${skill}/ with a SKILL.md at ${commit}`);
  }
  if (found.length > 1) throw new Refusal(`two skill folders named ${skill} at ${commit}`);
  return (found[0] as string).replace(/\/SKILL\.md$/, "");
}

/**
 * Refuses unless every entry of the commit's tree under `folders` is a
 * regular file whose checked-out bytes are its blob's. A symlink (mode
 * 120000) or a submodule is refused, since the checkout turns a symlink into
 * a plain file holding its target; a file a `.gitattributes` filter or eol
 * rule changed on checkout is refused too.
 */
async function refuseUnlessVerbatim(
  git: Git,
  checkout: string,
  commit: string,
  folders: string[],
): Promise<void> {
  const tree = await git(["ls-tree", "-r", "-z", "HEAD", "--", ...folders]);
  for (const entry of tree.split("\0")) {
    if (entry === "") continue;
    const [meta = "", path = ""] = entry.split("\t");
    const [mode = "", , oid = ""] = meta.split(" ");
    if (!REGULAR_MODES.has(mode)) {
      throw new Refusal(`${path} at ${commit} is not a regular file (mode ${mode})`);
    }
    if (blobId(readFileSync(join(checkout, path)), oid.length) !== oid) {
      throw new Refusal(
        `${path} at ${commit} checked out unlike its blob (a .gitattributes rule?)`,
      );
    }
  }
}

/** git's object id for a blob of `bytes`: sha1, or sha256 in a sha256 repo (a 64-character id). */
function blobId(bytes: Buffer, idLength: number): string {
  const hash = createHash(idLength === 64 ? "sha256" : "sha1");
  return hash.update(`blob ${bytes.length}\0`).update(bytes).digest("hex");
}

/** NOTICE's whole text as a function of its marked section's new body; refuses a NOTICE without one. */
function noticeTemplate(cwd: string): (body: string) => string {
  const path = join(cwd, NOTICE);
  const text = existsSync(path) ? readFileSync(path, "utf8") : "";
  const lines = text.split("\n");
  const begins = lines.flatMap((line, i) => (line === BEGIN ? [i] : []));
  const ends = lines.flatMap((line, i) => (line === END ? [i] : []));
  const [begin] = begins;
  const [end] = ends;
  if (
    begins.length !== 1 ||
    ends.length !== 1 ||
    begin === undefined ||
    end === undefined ||
    end < begin
  ) {
    throw new Refusal(
      "NOTICE has no marked mattpocock/skills section (one BEGIN line, then one END line)",
    );
  }
  const before = lines.slice(0, begin + 1);
  const after = lines.slice(end);
  return (body) => [...before, body, ...after].join("\n");
}

/** The marked section's body: where the skills came from, then their LICENSE. */
function sectionBody(commit: string, license: string): string {
  return [
    `${VENDOR}/ holds skills copied verbatim from`,
    `${UPSTREAM} at commit ${commit},`,
    "under this license:",
    "",
    license.trimEnd(),
  ].join("\n");
}

// --- vendor-update --verify --------------------------------------------------

function verify(cwd: string): string {
  const lock = readLock(cwd);
  const unlocked = VENDORED.find((skill) => lock.files[`${skill}/SKILL.md`] === undefined);
  if (unlocked !== undefined) {
    throw new Refusal(`${LOCK} locks no ${unlocked}/SKILL.md (a Vendored skill, ADR 0037)`);
  }
  const onDisk = existsSync(join(cwd, VENDOR)) ? hashes(cwd) : {};
  const offences: string[] = [];
  const paths = [...new Set([...Object.keys(lock.files), ...Object.keys(onDisk)])].sort();
  for (const path of paths) {
    const want = lock.files[path];
    const have = onDisk[path];
    if (want === undefined) offences.push(`${VENDOR}/${path} is not in the lock`);
    else if (have === undefined) offences.push(`${VENDOR}/${path} is missing`);
    else if (have !== want) offences.push(`${VENDOR}/${path} changed since the lock`);
  }
  const [first] = offences;
  if (first !== undefined) {
    const more = offences.length - 1;
    const tail =
      more === 0
        ? ""
        : ` (and ${more} more ${more === 1 ? "file differs" : "files differ"} from the lock)`;
    throw new Refusal(`${first}${tail}`);
  }
  return `verified ${paths.length} files against the lock at ${lock.commit}`;
}

function readLock(cwd: string): Lock {
  const path = join(cwd, LOCK);
  if (!existsSync(path)) throw new Refusal(`no lock at ${LOCK}`);
  let lock: unknown;
  try {
    lock = JSON.parse(readFileSync(path, "utf8"));
  } catch {
    throw new Refusal(`${LOCK} is not a lock`);
  }
  if (!isLock(lock)) throw new Refusal(`${LOCK} is not a lock`);
  if (lock.repo !== UPSTREAM) throw new Refusal(`${LOCK} is not a lock of ${UPSTREAM}`);
  return lock;
}

function isLock(value: unknown): value is Lock {
  if (typeof value !== "object" || value === null) return false;
  const { repo, commit, files } = value as Record<string, unknown>;
  return (
    typeof repo === "string" &&
    typeof commit === "string" &&
    FULL_SHA.test(commit) &&
    typeof files === "object" &&
    files !== null &&
    !Array.isArray(files) &&
    Object.values(files).every((hash) => typeof hash === "string" && SHA256.test(hash))
  );
}

// --- shared ------------------------------------------------------------------

/**
 * Every file under vendor/mattpocock-skills/ (dotfiles too), relative to it
 * with `/`, → its sha256, sorted by path. Anything that is neither a regular file nor a folder (a
 * symlink, say) is refused: the lock can only vouch for bytes.
 */
function hashes(cwd: string): Record<string, string> {
  const root = join(cwd, VENDOR);
  const out: Record<string, string> = {};
  const paths = readdirSync(root, { recursive: true, encoding: "utf8" })
    .map((path) => path.replaceAll("\\", "/"))
    .sort();
  for (const path of paths) {
    const full = join(root, path);
    const entry = lstatSync(full);
    if (entry.isDirectory()) continue;
    if (!entry.isFile()) throw new Refusal(`${VENDOR}/${path} is not a regular file`);
    out[path] = createHash("sha256").update(readFileSync(full)).digest("hex");
  }
  return out;
}

if (import.meta.main) await runMain("vendor-update", main);
