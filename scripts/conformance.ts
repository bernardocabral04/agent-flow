// The conformance command: the contract's text checks C1 to C12 on one SCOPE
// root (docs/agents/patterns.md, "How the checks run").
//
// Usage: bun scripts/conformance.ts <crates|web/src|harness|scripts>
//        (alias: bun run conformance <root>)
// Reads the root's files and `docs/agents/ledgers/C<n>.txt` under the working
// directory; runs no program, reaches no network and writes nothing. A root
// that does not exist passes. Exit 0 prints `pass <root>`; exit 1 prints one
// `<rule ID> <path>: <text>` line per offence (the rule ID, never the check
// ID: ADR 0015) and one stderr line; exit 2 is a usage error. A ledger entry
// is `<path>: <text>`, and one entry silences one offence of its check.
// Serves SCR-1, SCR-2, SCR-6 and checks DS-1, RS-4, VRB-16, VW-6, BST-1,
// SW-1, SW-2, EXE-1, SCR-4, RS-13, DS-2, CHIP-14 and DS-8 (ADR 0038, 0039,
// 0040; C8 to C11 from the Garden, ticket 110; C12 from ADR 0045).

import { LEDGERS, matchesAny, ROOTS, readText, SCOPE, walk } from "./lib/files.ts";
import { type Io, runMain } from "./lib/io.ts";

/** Reads a repo-relative file, or null when it is missing. */
export type Read = (path: string) => string | null;
/** One offence: the rule it breaks and the offending text, trimmed. */
export interface Offence {
  rule: string;
  text: string;
}
/** The offences of one file, in file order. */
export type Find = (path: string, text: string, read: Read) => Offence[];

export interface Check {
  id: string;
  /** The recipe rules it checks, as the Check cells name them. */
  rule: string;
  /** The SCOPE roots it runs under. */
  root: readonly string[];
  /** The files it reads, repo-relative globs. */
  files: readonly string[];
  /** Files it never reads; always covers its own samples. */
  except: readonly string[];
  find: Find;
}

/** A check never reads its own good and bad samples. */
const SAMPLES = "scripts/fixtures/conformance/**";
/** SCOPE's globs under web/src. */
const WEB_SRC = SCOPE.filter((glob) => glob.startsWith("web/src/"));

/** A banned pattern, or one some files are spared. */
export type Pattern = RegExp | { match: RegExp; except: readonly string[] };

/**
 * A ban of `rule`: a file's lines holding any of `patterns`, optionally only
 * on some files. A `mask` blanks the text the ban must not read (keeping
 * every line break), and the offence is the file's own line, trimmed. A line
 * is one offence however many patterns it holds.
 */
export function ban(
  rule: string,
  patterns: readonly Pattern[],
  where: {
    files?: readonly string[];
    except?: readonly string[];
    mask?: (text: string) => string;
  } = {},
): Find {
  return (path, text) => {
    if (where.files && !matchesAny(path, where.files)) return [];
    if (where.except && matchesAny(path, where.except)) return [];
    const live = patterns.flatMap((p) =>
      p instanceof RegExp ? [p] : matchesAny(path, p.except) ? [] : [p.match],
    );
    if (live.length === 0) return [];
    const lines = text.split("\n");
    const read = where.mask ? where.mask(text).split("\n") : lines;
    const found: Offence[] = [];
    read.forEach((line, i) => {
      if (live.some((pattern) => pattern.test(line))) {
        found.push({ rule, text: (lines[i] ?? "").trim() });
      }
    });
    return found;
  };
}

/** Several bans as one check's find. */
function bans(...finds: Find[]): Find {
  return (path, text, read) => finds.flatMap((find) => find(path, text, read));
}

/** Replaces `text[from, to)` with spaces, keeping its line breaks. */
function blank(text: string, from: number, to: number): string {
  return text.slice(0, from) + text.slice(from, to).replace(/[^\n]/g, " ") + text.slice(to);
}

/**
 * Blanks every `#[cfg(test)]` module in Rust text (RS-4 allows tests). The
 * module's braces are matched by count, so a brace inside a string or a char
 * literal can end it early: a known limit of a text check.
 */
export function maskTestModules(text: string): string {
  const start = /#\[cfg\(test\)\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{/g;
  let out = text;
  for (let match = start.exec(text); match !== null; match = start.exec(text)) {
    let depth = 1;
    let i = match.index + match[0].length;
    while (i < text.length && depth > 0) {
      if (text[i] === "{") depth++;
      else if (text[i] === "}") depth--;
      i++;
    }
    out = blank(out, match.index, i);
    start.lastIndex = i;
  }
  return out;
}

/**
 * Blanks everything in TS or TSX text but the contents of its strings and
 * template literals, across lines, so only text inside a string is read:
 * `this.#bad` and `#bad in o` are code. A text check's limits: a quote in a
 * regex literal or in JSX text opens a string (a `'` or `"` one ends at the
 * line's end).
 */
export function maskOutsideStrings(text: string): string {
  const out = text.split("");
  const keep = new Array<boolean>(text.length).fill(false);
  // Each open template literal's `${` depth, innermost last.
  const templates: number[] = [];
  let i = 0;
  const inTemplateText = () => templates.length > 0 && templates[templates.length - 1] === 0;
  while (i < text.length) {
    const c = text[i];
    if (inTemplateText()) {
      if (c === "\\") {
        keep[i] = keep[i + 1] = true;
        i += 2;
      } else if (c === "`") {
        templates.pop();
        i++;
      } else if (c === "$" && text[i + 1] === "{") {
        templates[templates.length - 1] = 1;
        i += 2;
      } else {
        keep[i] = true;
        i++;
      }
      continue;
    }
    if (c === "/" && text[i + 1] === "/") {
      while (i < text.length && text[i] !== "\n") i++;
    } else if (c === "/" && text[i + 1] === "*") {
      const end = text.indexOf("*/", i + 2);
      i = end === -1 ? text.length : end + 2;
    } else if (c === '"' || c === "'") {
      i++;
      while (i < text.length && text[i] !== c && text[i] !== "\n") {
        if (text[i] === "\\") keep[i++] = true;
        keep[i++] = true;
      }
      i++;
    } else if (c === "`") {
      templates.push(0);
      i++;
    } else {
      const top = templates.length - 1;
      if (top >= 0 && c === "{") templates[top] = (templates[top] ?? 0) + 1;
      if (top >= 0 && c === "}") templates[top] = (templates[top] ?? 1) - 1;
      i++;
    }
  }
  for (let j = 0; j < out.length; j++) if (!keep[j] && out[j] !== "\n") out[j] = " ";
  return out.join("");
}

/**
 * Blanks every comment in TS or TSX text, keeping its line breaks, and reads
 * everything else, strings and template literals included, so a `//` inside a
 * string is not a comment. A text check's limit: a quote in a regex literal
 * or in JSX text opens a string (a `'` or `"` one ends at the line's end).
 */
export function maskComments(text: string): string {
  const out = text.split("");
  // Each open template literal's `${` depth, innermost last.
  const templates: number[] = [];
  const blankRun = (from: number, to: number) => {
    for (let j = from; j < to; j++) if (out[j] !== "\n") out[j] = " ";
  };
  let i = 0;
  while (i < text.length) {
    const c = text[i];
    if (templates.length > 0 && templates[templates.length - 1] === 0) {
      if (c === "\\") i += 2;
      else if (c === "`") {
        templates.pop();
        i++;
      } else if (c === "$" && text[i + 1] === "{") {
        templates[templates.length - 1] = 1;
        i += 2;
      } else i++;
      continue;
    }
    if (c === "/" && text[i + 1] === "/") {
      const from = i;
      while (i < text.length && text[i] !== "\n") i++;
      blankRun(from, i);
    } else if (c === "/" && text[i + 1] === "*") {
      const end = text.indexOf("*/", i + 2);
      const to = end === -1 ? text.length : end + 2;
      blankRun(i, to);
      i = to;
    } else if (c === '"' || c === "'") {
      i++;
      while (i < text.length && text[i] !== c && text[i] !== "\n") i += text[i] === "\\" ? 2 : 1;
      i++;
    } else if (c === "`") {
      templates.push(0);
      i++;
    } else {
      const top = templates.length - 1;
      if (top >= 0 && c === "{") templates[top] = (templates[top] ?? 0) + 1;
      if (top >= 0 && c === "}") templates[top] = (templates[top] ?? 1) - 1;
      i++;
    }
  }
  return out.join("");
}

/**
 * Collapses each Rust `process::{…}` use group onto its first line, as
 * `process::{Command}` when it names `Command`, so a group that imports it
 * reads as one line however many lines it spans.
 */
export function maskUseGroups(text: string): string {
  return text.replace(/\bprocess::\{[^}]*\}/g, (group) => {
    const breaks = "\n".repeat(group.split("\n").length - 1);
    return (/\bCommand\b/.test(group) ? "process::{Command}" : "process::{}") + breaks;
  });
}

/**
 * Blanks every selector and at-rule prelude in CSS text (the text before a
 * `{`), so only declarations are read: `#feed {` is an id, not a colour.
 */
export function maskCssSelectors(text: string): string {
  let out = text;
  let start = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === "{") out = blank(out, start, i);
    if (c === "{" || c === "}" || c === ";") start = i + 1;
  }
  return out;
}

/** C3: a verb file declares `pub const EXAMPLE` and main.rs names it. */
const verbIsDeclared: Find = (path, text, read) => {
  const verb = path.slice(path.lastIndexOf("/") + 1, -".rs".length);
  const found: Offence[] = [];
  if (!/\bpub\s+const\s+EXAMPLE\b/.test(text)) {
    found.push({ rule: "VRB-16", text: "no pub const EXAMPLE" });
  }
  const mainRs = "crates/cli/src/main.rs";
  if (!new RegExp(`\\bverbs::${verb}\\b`).test(read(mainRs) ?? "")) {
    found.push({ rule: "VRB-16", text: `not named as verbs::${verb} in ${mainRs}` });
  }
  return found;
};

/**
 * C8: a `#[cfg(test)]` module (also under `cfg(all(test, …))` or
 * `cfg(any(test, …))`, never `not(test)`) sits only in `crates/schema/src`
 * or `crates/compiler/src`, and is named `tests`. Only an attribute that
 * opens its line counts, so a comment or a string naming one does not;
 * other attributes and comment lines may stand between it and the `mod`.
 * The offence is the module's own line.
 */
const testModulesInPlace: Find = (path, text) => {
  const pure = matchesAny(path, ["crates/schema/src/**", "crates/compiler/src/**"]);
  const lines = text.split("\n");
  const found: Offence[] = [];
  const module =
    /^[ \t]*#\[cfg\((?:test|(?:all|any)\((?:(?!\bnot\()[^\]])*\btest\b[^\]]*\))\)\](?:\s|#\[[^\]]*\]|\/\/[^\n]*)*((?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+))/gm;
  for (let match = module.exec(text); match !== null; match = module.exec(text)) {
    if (pure && match[2] === "tests") continue;
    const at = match.index + match[0].length - (match[1] ?? "").length;
    const line = text.slice(0, at).split("\n").length - 1;
    found.push({ rule: "RS-13", text: (lines[line] ?? "").trim() });
  }
  return found;
};

/** A number with a length or time unit, never zero; `-1px` counts. */
const CSS_LENGTH =
  /(?<![\w.#-])-?(?:\d*[1-9]\d*(?:\.\d+)?|\d*\.\d*[1-9]\d*)(?:px|rem|em|ch|ex|lh|rlh|[dsl]?v(?:h|w|min|max|i|b)|cq(?:w|h|i|b|min|max)|ms|s|pt|pc|cm|mm|q|in)\b/i;

/**
 * A `calc()`, `min()`, `max()` or `clamp()` over a token that multiplies or
 * divides by a number other than 1 or -1.
 */
function scalesAToken(value: string): boolean {
  for (const call of value.matchAll(/\b(?:calc|min|max|clamp)\(([^;]*)/g)) {
    const body = call[1] ?? "";
    if (!body.includes("var(")) continue;
    const operands = [
      ...body.matchAll(/[*/]\s*(-?\d*\.?\d+)/g),
      ...body.matchAll(/(-?\d*\.?\d+)\s*\*/g),
    ];
    if (operands.some((m) => Math.abs(Number(m[1])) !== 1)) return true;
  }
  return false;
}

/** Blanks every match of `pattern` in `text`, keeping its line breaks. */
function blankAll(text: string, pattern: RegExp): string {
  return text.replace(pattern, (found) => found.replace(/[^\n]/g, " "));
}

/**
 * C9: in CSS outside tokens.css, a declaration holds no length or time
 * literal, no scaled token and no literal `font-family`, and an `@media` or
 * `@container` query no length. Comments, strings and `url()` are not read,
 * a selector is not a declaration, and an `@font-face` block names its
 * family. A value is read line by line.
 */
const sizesFromTokens: Find = (_path, text) => {
  const lines = text.split("\n");
  const bare = blankAll(text, /\/\*[\s\S]*?\*\//g);
  const faces = blankAll(bare, /@font-face\s*\{[^}]*\}/g);
  const values = blankAll(maskCssSelectors(faces), /"[^"\n]*"|'[^'\n]*'|\burl\([^)]*\)/g).split(
    "\n",
  );
  const found: Offence[] = [];
  bare.split("\n").forEach((line, i) => {
    const value = values[i] ?? "";
    const query = /@(?:media|container)\b/.test(line) && CSS_LENGTH.test(line);
    const family = /\bfont-family\s*:(?![^;]*\bvar\()/.test(value);
    if (query || family || CSS_LENGTH.test(value) || scalesAToken(value)) {
      found.push({ rule: "DS-2", text: (lines[i] ?? "").trim() });
    }
  });
  return found;
};

/**
 * C10: a shell run as a program, in a string between `quotes`: the whole
 * string is a shell's name or path (sh, bash, dash, ksh, zsh, fish, under
 * any directory), or the string holds a shell's command line (a shell name,
 * then a flag cluster holding c, as in -c or -lc). Rust's quote is only the
 * double one, so a doc comment's backticks are not a string; a comment
 * quoting one counts, a text check's limit.
 */
function shellIn(quotes: string): RegExp[] {
  const q = `[${quotes}]`;
  const shell = "(?:(?:ba|da|k|z)?sh|fish)";
  return [
    new RegExp(String.raw`${q}(?:[\w.-]*\/)*${shell}${q}`),
    new RegExp(String.raw`${q}[^${quotes}]*(?<![\w-])${shell}(?:\s+-\w+)*?\s+-\w*c\b`),
  ];
}

/** A chip component's name where it is declared. */
const CHIP_COMPONENT = /\b(?:function|const|class)\s+([A-Z]\w*Chip)\b/;

/**
 * C11: a `web/src/ui/<Name>Chip.tsx` declares `<Name>Chip` and no other
 * chip component, and sets a `title` and a `data-*` attribute (CHIP-14's
 * own component, one chip per file).
 */
const chipInItsOwnFile: Find = (path, text) => {
  const file = path.slice(path.lastIndexOf("/") + 1, -".tsx".length);
  const found: Offence[] = [];
  let declared = false;
  for (const line of text.split("\n")) {
    const name = CHIP_COMPONENT.exec(line)?.[1];
    if (name === file) declared = true;
    else if (name !== undefined) found.push({ rule: "CHIP-14", text: line.trim() });
  }
  if (!declared) found.push({ rule: "CHIP-14", text: `no ${file}` });
  if (!/(?<![\w-])title=/.test(text)) found.push({ rule: "CHIP-14", text: "no title" });
  if (!/\bdata-[\w-]+=/.test(text)) found.push({ rule: "CHIP-14", text: "no data-* attribute" });
  return found;
};

// Patterns are written so their own source text never matches them.
const FETCH = /\bfetch\(/;
// A hex colour, never right after `.` (a private member, `this.#bad`), `&` (an
// HTML entity) or a word character.
const HEX = String.raw`(?<![&\w.])#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})\b`;
// In CSS, only in a declaration's value (selectors are masked first).
const HEX_IN_CSS = new RegExp(HEX);
// In TS and TSX, only inside a string or a template (all else is masked first).
const HEX_IN_STRING = new RegExp(HEX);
const COLOUR_FUNCTION = /\b(?:rgba?|hsla?|oklch)\(/;
// C12: the three places that draw an `<img>` or make a `blob:` URL (DS-8).
const IMAGE_HOMES = [
  "web/src/ui/ProjectMark.tsx",
  "web/src/api/projectIcon.ts",
  "web/src/markdown/**",
] as const;
// An import of `lucideByName`, static or dynamic, with or without `.ts`.
const LUCIDE_BY_NAME_IMPORT = /(?:\bfrom|\bimport)\s*\(?\s*["'][^"']*lucideByName(?:\.ts)?["']/;
export const CHECKS: readonly Check[] = [
  {
    id: "C1",
    rule: "DS-1",
    root: ["web/src"],
    files: WEB_SRC,
    except: ["web/src/styles/tokens.css", SAMPLES],
    find: bans(
      ban("DS-1", [HEX_IN_CSS, COLOUR_FUNCTION], {
        files: ["**/*.css"],
        mask: maskCssSelectors,
      }),
      ban("DS-1", [HEX_IN_STRING, COLOUR_FUNCTION], {
        except: ["**/*.css"],
        mask: maskOutsideStrings,
      }),
    ),
  },
  {
    id: "C2",
    rule: "RS-4",
    root: ["crates"],
    files: ["crates/**/*.rs"],
    except: [
      "crates/cli/src/io.rs",
      "crates/*/tests/**",
      "crates/**/tests.rs",
      "crates/**/generated.rs",
      "crates/**/generated/**",
      SAMPLES,
    ],
    find: ban("RS-4", [/\b(?:e?println|e?print|dbg)!/, /\bprocess::exit\b/], {
      mask: maskTestModules,
    }),
  },
  {
    id: "C3",
    rule: "VRB-16",
    root: ["crates"],
    files: ["crates/cli/src/verbs/*.rs"],
    except: ["crates/cli/src/verbs/mod.rs", SAMPLES],
    find: verbIsDeclared,
  },
  {
    id: "C4",
    rule: "VW-6",
    root: ["web/src"],
    files: WEB_SRC,
    except: ["web/src/api/**", SAMPLES],
    find: ban("VW-6", [
      // The worker's fetch( is SW-1's offence (C6), so it prints once.
      { match: FETCH, except: ["web/src/sw/**"] },
      /\bnew\s+EventSource\(/,
      /\bnew\s+WebSocket\(/,
      /(?:\bfrom|\bimport)\s*\(?\s*["'][^"']*generated\/routes(?:\.ts)?["']/,
    ]),
  },
  {
    id: "C5",
    rule: "BST-1",
    root: ["web/src"],
    files: WEB_SRC,
    except: ["web/src/store/**", SAMPLES],
    find: ban("BST-1", [
      /\b(?:indexedDB|localStorage|sessionStorage)\b/,
      // The worker's caches is SW-1's offence (C6), so it prints once.
      { match: /\bcaches\b/, except: ["web/src/sw/**"] },
    ]),
  },
  {
    id: "C6",
    rule: "SW-1, SW-2",
    root: ["web/src"],
    files: WEB_SRC,
    except: [SAMPLES],
    find: bans(
      ban(
        "SW-1",
        [FETCH, /\bcaches\b/, /\bimportScripts\(/, /\baddEventListener\(\s*["'`]fetch["'`]/],
        { files: ["web/src/sw/**"] },
      ),
      ban("SW-2", [/\bnavigator\.serviceWorker\b/], { except: ["web/src/api/push.ts"] }),
    ),
  },
  {
    id: "C7",
    rule: "EXE-1, SCR-4",
    root: ["crates", "scripts"],
    files: ["crates/**/*.rs", "scripts/**/*.ts"],
    except: ["crates/exec/**", "crates/*/tests/**", "scripts/lib/exec.ts", SAMPLES],
    find: bans(
      ban(
        "EXE-1",
        [
          /\bprocess::Command\b/,
          /\bprocess::\{Command\}/,
          /\btokio::process\b/,
          /\bCommand::new\b/,
        ],
        { files: ["crates/**"], mask: maskUseGroups },
      ),
      ban("SCR-4", [/child[_]process/, /\bBun\.spawn(?:Sync)?\b/, /\bBun\.\$/], {
        files: ["scripts/**"],
      }),
    ),
  },
  {
    id: "C8",
    rule: "RS-13",
    root: ["crates"],
    files: ["crates/*/src/**/*.rs"],
    except: [SAMPLES],
    find: testModulesInPlace,
  },
  {
    id: "C9",
    rule: "DS-2",
    root: ["web/src"],
    files: ["web/src/**/*.css"],
    except: ["web/src/styles/tokens.css", SAMPLES],
    find: sizesFromTokens,
  },
  {
    id: "C10",
    rule: "EXE-1, SCR-4",
    root: ["crates", "scripts"],
    files: ["crates/*/src/**/*.rs", "scripts/**/*.ts"],
    except: ["scripts/**/*.test.ts", SAMPLES],
    find: bans(
      ban("EXE-1", shellIn('"'), { files: ["crates/**"] }),
      ban("SCR-4", shellIn(`"'\``), { files: ["scripts/**"] }),
    ),
  },
  {
    id: "C11",
    rule: "CHIP-14",
    root: ["web/src"],
    files: ["web/src/ui/*Chip.tsx"],
    except: ["web/src/ui/Chip.tsx", SAMPLES],
    find: chipInItsOwnFile,
  },
  {
    id: "C12",
    rule: "DS-8",
    root: ["web/src"],
    files: ["web/src/**/*.ts", "web/src/**/*.tsx"],
    except: [SAMPLES],
    find: ban(
      "DS-8",
      [
        { match: /<img(?![\w-])/, except: IMAGE_HOMES },
        { match: /\bURL\.createObjectURL\(/, except: IMAGE_HOMES },
        { match: LUCIDE_BY_NAME_IMPORT, except: ["web/src/ui/ProjectMark.tsx"] },
      ],
      { mask: maskComments },
    ),
  },
];

const USAGE = `conformance: usage: bun scripts/conformance.ts <${ROOTS.join("|")}>`;

export async function main(argv: string[], io: Io): Promise<number> {
  const root = argv.length === 1 ? argv[0]?.replace(/\/+$/, "") : undefined;
  if (root === undefined || !ROOTS.includes(root)) {
    io.err(USAGE);
    return 2;
  }
  const read: Read = (path) => readText(io.cwd, path);

  const offences: string[] = [];
  for (const check of CHECKS) {
    if (!check.root.includes(root)) continue;
    const ledger = ledgerOf(read(`${LEDGERS}/${check.id}.txt`));
    for (const path of walk(io.cwd, root, check.files, check.except)) {
      for (const offence of check.find(path, read(path) ?? "", read)) {
        const entry = `${path}: ${offence.text}`;
        const left = ledger.get(entry) ?? 0;
        if (left > 0) ledger.set(entry, left - 1);
        else offences.push(`${offence.rule} ${entry}`);
      }
    }
  }

  if (offences.length === 0) {
    io.out(`pass ${root}`);
    return 0;
  }
  for (const line of offences) io.out(line);
  io.err(
    `conformance: ${root}: ${offences.length} ${offences.length === 1 ? "offence" : "offences"}`,
  );
  return 1;
}

/** A ledger's entries, each counted: one line silences one offence. */
function ledgerOf(text: string | null): Map<string, number> {
  const entries = new Map<string, number>();
  for (const line of (text ?? "").split("\n")) {
    const entry = line.trim();
    if (entry !== "") entries.set(entry, (entries.get(entry) ?? 0) + 1);
  }
  return entries;
}

if (import.meta.main) await runMain("conformance", main);
