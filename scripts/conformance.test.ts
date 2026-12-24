// Tests for scripts/conformance.ts (SCR-5, SCR-6; ADR 0038, 0040): each check
// on its good and bad sample under scripts/fixtures/conformance/C<n>/, the
// ledger, and the command's codes. main runs in-process with testIo.
import { afterAll, describe, expect, test } from "bun:test";
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { CHECKS, main } from "./conformance.ts";
import { readText, walk } from "./lib/files.ts";
import { testIo } from "./lib/io.ts";

const REPO = join(import.meta.dir, "..");
/** The checks whose ledgers start empty; the Garden's (C8 to C11) start measured. */
const EMPTY_AT_START = ["C1", "C2", "C3", "C4", "C5", "C6", "C7", "C12"];
const FIXTURES = join(import.meta.dir, "fixtures/conformance");

const temps: string[] = [];
function tempRepo(): string {
  const dir = mkdtempSync(join(tmpdir(), "conformance-"));
  temps.push(dir);
  return dir;
}
afterAll(() => {
  for (const dir of temps) rmSync(dir, { recursive: true, force: true });
});

async function conformance(cwd: string, root: string) {
  const io = testIo({ cwd });
  const code = await main([root], io);
  return { code, stdout: io.stdout, stderr: io.stderr };
}

describe("CHECKS", () => {
  test("holds C1 to C12, one entry each, in order", () => {
    expect(CHECKS.map((c) => c.id)).toEqual([
      "C1",
      "C2",
      "C3",
      "C4",
      "C5",
      "C6",
      "C7",
      "C8",
      "C9",
      "C10",
      "C11",
      "C12",
    ]);
  });

  test("C1 to C7 and C12 keep an empty ledger; the Garden's checks start from a measured one", () => {
    for (const check of CHECKS) {
      const ledger = readFileSync(join(REPO, `docs/agents/ledgers/${check.id}.txt`), "utf8");
      if (EMPTY_AT_START.includes(check.id)) expect(ledger).toBe("");
      // An entry is `<path>: <text>`, one per line, never blank.
      for (const line of ledger.split("\n").filter((l) => l !== "")) {
        expect(line).toMatch(/^[\w./-]+: \S/);
      }
    }
  });

  test("the Garden's ledgers hold exactly the offenders measured on this tree", () => {
    const read = (path: string) => readText(REPO, path);
    for (const check of CHECKS.filter((c) => !EMPTY_AT_START.includes(c.id))) {
      const measured: string[] = [];
      for (const root of check.root) {
        for (const path of walk(REPO, root, check.files, check.except)) {
          for (const offence of check.find(path, read(path) ?? "", read)) {
            measured.push(`${path}: ${offence.text}`);
          }
        }
      }
      const ledger = (read(`docs/agents/ledgers/${check.id}.txt`) ?? "")
        .split("\n")
        .filter((line) => line !== "");
      expect([check.id, ledger.sort()]).toEqual([check.id, measured.sort()]);
    }
  });

  test("each check has a good and a bad sample", () => {
    for (const check of CHECKS) {
      expect(existsSync(join(FIXTURES, check.id, "good"))).toBe(true);
      expect(existsSync(join(FIXTURES, check.id, "bad"))).toBe(true);
      expect(existsSync(join(FIXTURES, check.id, "expected.txt"))).toBe(true);
    }
  });
});

// Each check's bad sample prints exactly `C<n>/expected.txt`, root by root in
// the order of the check's roots. The expected lines live beside the samples,
// which no check reads, so this file never holds a banned text itself.
for (const check of CHECKS) {
  describe(`${check.id} (${check.rule})`, () => {
    test("passes its good sample under each of its roots", async () => {
      for (const root of check.root) {
        expect(await conformance(join(FIXTURES, check.id, "good"), root)).toEqual({
          code: 0,
          stdout: [`pass ${root}`],
          stderr: [],
        });
      }
    });

    test("fails its bad sample, one line per offence", async () => {
      const expected = readFileSync(join(FIXTURES, check.id, "expected.txt"), "utf8")
        .split("\n")
        .filter((line) => line !== "");
      const printed: string[] = [];
      for (const root of check.root) {
        const result = await conformance(join(FIXTURES, check.id, "bad"), root);
        expect(result.code).toBe(1);
        expect(result.stderr).toEqual([`conformance: ${root}: ${result.stdout.length} offences`]);
        printed.push(...result.stdout);
      }
      expect(printed).toEqual(expected);
    });
  });
}

describe("the ledger", () => {
  function repoWithTwoOffences(ledger: string): string {
    const repo = tempRepo();
    mkdirSync(join(repo, "web/src/views"), { recursive: true });
    writeFileSync(join(repo, "web/src/views/a.css"), ".a { color: #fff; }\n.b { color: #fff; }\n");
    mkdirSync(join(repo, "docs/agents/ledgers"), { recursive: true });
    writeFileSync(join(repo, "docs/agents/ledgers/C1.txt"), ledger);
    return repo;
  }

  test("a ledger line silences exactly one offence", async () => {
    const repo = repoWithTwoOffences("web/src/views/a.css: .a { color: #fff; }\n");
    expect(await conformance(repo, "web/src")).toEqual({
      code: 1,
      stdout: ["DS-1 web/src/views/a.css: .b { color: #fff; }"],
      stderr: ["conformance: web/src: 1 offence"],
    });
  });

  test("a ledger line for each offence passes", async () => {
    const repo = repoWithTwoOffences(
      "web/src/views/a.css: .a { color: #fff; }\n\nweb/src/views/a.css: .b { color: #fff; }\n",
    );
    expect((await conformance(repo, "web/src")).code).toBe(0);
  });

  test("the same offence twice needs two ledger lines", async () => {
    const repo = tempRepo();
    cpSync(join(FIXTURES, "C5/bad"), repo, { recursive: true });
    writeFileSync(
      join(repo, "web/src/views/Twice.tsx"),
      "localStorage.clear();\nlocalStorage.clear();\n",
    );
    mkdirSync(join(repo, "docs/agents/ledgers"), { recursive: true });
    writeFileSync(
      join(repo, "docs/agents/ledgers/C5.txt"),
      'web/src/views/Twice.tsx: localStorage.clear();\nweb/src/views/Settings.tsx: localStorage.setItem("theme", "dark");\n',
    );
    expect(await conformance(repo, "web/src")).toEqual({
      code: 1,
      stdout: [
        'BST-1 web/src/sw/sw.ts: const theme = localStorage.getItem("agent-flow:theme");',
        'BST-1 web/src/sw/sw.ts: indexedDB.open("agent-flow");',
        'BST-1 web/src/views/Settings.tsx: indexedDB.deleteDatabase("agent-flow");',
        'BST-1 web/src/views/Settings.tsx: caches.delete("v1");',
        'BST-1 web/src/views/Settings.tsx: return <p>{sessionStorage.getItem("x")}</p>;',
        "BST-1 web/src/views/Twice.tsx: localStorage.clear();",
      ],
      stderr: ["conformance: web/src: 6 offences"],
    });
  });
});

describe("C1 in TS and TSX", () => {
  test("counts a hex only inside a string or a template, across lines and past a template's expressions", async () => {
    const repo = tempRepo();
    mkdirSync(join(repo, "web/src/views/x"), { recursive: true });
    writeFileSync(
      join(repo, "web/src/views/x/X.tsx"),
      [
        "// a comment naming #fff is not a colour",
        // biome-ignore lint/suspicious/noTemplateCurlyInString: TS source text, as data
        "const a = `x ${f({ y: `#fade` })} #abc`;",
        "const b = 'it\\'s #ddd';",
        "class C { #bad = 1; m(o: object) { return #bad in o && this.#bad; } }",
        "const c = `",
        "  border: 1px solid #0f0f0f;",
        "`;",
        '/* #eee */ const d = "#cafe";',
      ].join("\n"),
    );
    expect(await conformance(repo, "web/src")).toEqual({
      code: 1,
      stdout: [
        // biome-ignore lint/suspicious/noTemplateCurlyInString: TS source text, as data
        "DS-1 web/src/views/x/X.tsx: const a = `x ${f({ y: `#fade` })} #abc`;",
        "DS-1 web/src/views/x/X.tsx: const b = 'it\\'s #ddd';",
        "DS-1 web/src/views/x/X.tsx: border: 1px solid #0f0f0f;",
        'DS-1 web/src/views/x/X.tsx: /* #eee */ const d = "#cafe";',
      ],
      stderr: ["conformance: web/src: 4 offences"],
    });
  });
});

describe("C12 in TS and TSX", () => {
  test("reads code and strings but no comment, across lines and past a template's expressions", async () => {
    const repo = tempRepo();
    mkdirSync(join(repo, "web/src/views"), { recursive: true });
    writeFileSync(
      join(repo, "web/src/views/X.tsx"),
      [
        "// an <img> in a line comment, and URL.createObjectURL(",
        "/* a block comment naming <img>",
        '   and import { x } from "../ui/lucideByName"; */',
        'const a = "// not a comment" + <img src="a" />;',
        // biome-ignore lint/suspicious/noTemplateCurlyInString: TS source text, as data
        "const b = `x ${f({ y: `z` })} ${<img />}`;",
        "const c = <img />; // trailing",
      ].join("\n"),
    );
    expect(await conformance(repo, "web/src")).toEqual({
      code: 1,
      stdout: [
        'DS-8 web/src/views/X.tsx: const a = "// not a comment" + <img src="a" />;',
        // biome-ignore lint/suspicious/noTemplateCurlyInString: TS source text, as data
        "DS-8 web/src/views/X.tsx: const b = `x ${f({ y: `z` })} ${<img />}`;",
        "DS-8 web/src/views/X.tsx: const c = <img />; // trailing",
      ],
      stderr: ["conformance: web/src: 3 offences"],
    });
  });
});

describe("the service worker", () => {
  test("an offence there prints once, under SW-1 alone", async () => {
    const repo = tempRepo();
    mkdirSync(join(repo, "web/src/sw"), { recursive: true });
    writeFileSync(join(repo, "web/src/sw/sw.ts"), 'await fetch("/x");\nawait caches.keys();\n');
    expect(await conformance(repo, "web/src")).toEqual({
      code: 1,
      stdout: [
        'SW-1 web/src/sw/sw.ts: await fetch("/x");',
        "SW-1 web/src/sw/sw.ts: await caches.keys();",
      ],
      stderr: ["conformance: web/src: 2 offences"],
    });
  });
});

describe("the command", () => {
  test("a root that does not exist passes", async () => {
    const empty = tempRepo();
    for (const root of ["crates", "web/src", "harness", "scripts"]) {
      expect(await conformance(empty, root)).toEqual({
        code: 0,
        stdout: [`pass ${root}`],
        stderr: [],
      });
    }
  });

  test("a root given with a trailing slash is the same root", async () => {
    expect((await conformance(join(FIXTURES, "C1/bad"), "web/src/")).code).toBe(1);
  });

  test("no root, two roots or a root outside SCOPE is a usage error", async () => {
    const usage = "conformance: usage: bun scripts/conformance.ts <crates|web/src|harness|scripts>";
    for (const argv of [[], ["crates", "scripts"], ["web"], ["docs"]]) {
      const io = testIo({ cwd: REPO });
      expect(await main(argv, io)).toBe(2);
      expect(io.stdout).toEqual([]);
      expect(io.stderr).toEqual([usage]);
    }
  });

  test("this repo's scripts pass with every bad sample present", async () => {
    expect(await conformance(REPO, "scripts")).toEqual({
      code: 0,
      stdout: ["pass scripts"],
      stderr: [],
    });
  });
});
