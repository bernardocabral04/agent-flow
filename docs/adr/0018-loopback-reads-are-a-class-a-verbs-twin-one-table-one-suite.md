---
status: accepted
ticket: drill effort, decision ticket 08 (`https://github.com/bernardocabral04/matt-board/blob/main/.scratch/drill/issues/08-local-route-pattern.md`), a pattern room (`PATTERN: new`); accepted by Bernardo on 2026-11-10
date: 2026-11-10
amends: ADR 0005 (the loopback read, its line amended 2026-10-12)
---

# Loopback reads are a class: a verb's twin, one table, one suite

The Board answers one read to its own machine without the request gate: `GET /local/show/<effort>`, the snapshot `matt-board show` prints, for a Claupit block that cannot run a command (ADR 0005, amended 2026-10-12). ADR 0005 allowed exactly that one read, by name. The Pattern draft for the drill effort (open item O4) found it built in a second shape. API routes are rows in the schema's frozen `ROUTES` table, their ids decoded with `decodeSegment` and their refusals coded. The loopback read is an inline regex in `server/src/http/local.ts` with a bare `decodeURIComponent`, and it picks 404 or 409 by whether the refusal's sentence starts with "no effort". The liveness-drill proposal then drew a second one, `/local/agents/<effort>`, serving the Mod's agent list.

A **loopback read** (CONTEXT.md) is now one building block with one shape, allowed as a class and enforced by a test.

## The rules

- **Who it is for.** A loopback read exists only for a reader on this machine that cannot run the command. It is always the twin of one `matt-board` verb: it answers what that verb prints and nothing else. A verb never reads the Board over HTTP. It takes its link facts over `mod.sock` (`askFacts`, ADR 0011), and that answer already holds every link's whole agent list. So `matt-board drill` needs no route for its own work, and no loopback read serves raw Board facts with no verb behind them.
- **One table.** Every loopback read is one entry in a table inside `server/src/http/local.ts`: its verb's name and the compiler function that verb also calls. Its path is always `/local/<verb>/<effort>`. The table is not in the schema's `ROUTES`, which stays the gated API.
- **One check, one matcher, one mapping.** The loopback check (a direct loopback peer, the board's own Host) runs before any entry is matched. One matcher serves every entry and decodes the effort id with `decodeSegment`. No read has a matcher of its own.
- **Named refusals, coded.** The compiler function returns its body, or a refusal with a kind, never a bare sentence. `localRead` maps the kind once for every read, into the API's `ErrorResponse` body:

  | Case | Status | Code |
  |---|---|---|
  | A refused peer (not direct loopback, or a foreign Host) | 403 | `forbidden` |
  | A missing effort | 404 | `not-found` |
  | An unreadable effort, or a compile that fails | 409 | `invalid` |
  | An unknown path under `/local/` | 404 | none |
  | Another method on a known path | 405, `allow: GET` | none |

  Only GET is allowed; HEAD answers 405. No code is added to the vocabulary.
- **Built in this effort.** The table, the named refusal and the suite are built by the drill effort whether or not the drill adds a read, and `show` moves into the table. The recipe's exemplar then meets its rows from the day the contract lands.
- **ADR 0005 allows the class.** A loopback read is allowed when all three hold: (1) it passes the loopback and Host check, (2) it is a GET that only reads, (3) it answers only what a `matt-board` verb already prints on this machine. A new read amends no ADR.
- **Enforced by one suite.** One Seam 1 suite pins the loopback reads by name, by hand, as the verbs are pinned in `test/seam1/01-skeleton.test.ts`. For every read it asserts the 200 body equal to its verb's output, both Host forms, the 403s, the 405, the 404 and each refusal's code. A new read fails that suite until it is named there. It is also named in the header comment of `server/src/http/local.ts`.

## The recipe rows

New rows:

| ID | Rule | Example | Check |
|---|---|---|---|
| LOC-9 | Every loopback read is one entry in the table in `server/src/http/local.ts`: its verb's name and the compiler function that verb also calls. Its path is always `/local/<verb>/<effort>`, the effort id decoded with `decodeSegment`; no read has a matcher of its own, and none is in the schema's `ROUTES`. | server/src/http/local.ts | review |
| LOC-10 | A loopback read exists only for a reader on this machine that cannot run the command, and it is always the twin of one `matt-board` verb: it answers what that verb prints and nothing else. A verb never reads the Board over HTTP; it takes its link facts from `askFacts` (VRB-6). | server/src/http/local.ts, command/src/verbs/show.ts | review |

Draft rows reworded. The Pattern draft is not a contract yet, so this is an edit of the draft: nothing is retired, and no ledger exists.

| ID | Rule | Example | Check |
|---|---|---|---|
| LOC-4 | A refusal is the API's `ErrorResponse` body, one line and its code: a refused peer is 403 `forbidden`, a missing effort 404 `not-found`, an unreadable effort 409 `invalid`. The compiler function returns its body or a refusal with a kind, `localRead` maps the kind once for every read, and a success is `Response.json(body)` with `cache-control: no-store`. | server/src/http/local.ts, server/src/compiler/snapshot.ts | review |
| LOC-7 | Loopback reads are tested in one Seam 1 suite that pins their names and runs over every one, with raw `node:http` requests to the instance's board port. For each read it asserts the 200 body equal to its verb's output, both Host forms, 403 for a forwarding or identity header and for a foreign Host, 405 for another method, 404 for another path, and each refusal's code. | test/seam1/34-show.test.ts | review |
| LOC-8 | Every loopback read is named in the header comment of `server/src/http/local.ts` and in the pinned list of the LOC-7 suite. ADR 0005 allows the class (a direct loopback peer with the board's Host, a GET that only reads, a verb's twin), so a new read amends no ADR. | server/src/http/local.ts | review |

LOC-1, LOC-2, LOC-3, LOC-5 and LOC-6 change only the term: "local route" becomes "loopback read". The `/local/` path, `LOCAL_PREFIX` and `localRead` keep their names.

## Considered options

- **Loopback reads as rows in the schema's `ROUTES`, with a new kind `local`.** Rejected. `ROUTES` is the gated API, and the web ships it. `createApp` runs the gate before `matchRoute`, so the pipeline would need a match before the gate, and one wrong `kind` would put a read on the wrong side of it. The gate bypass stays in one file, with one check in front of every entry.
- **A second inline regex beside the first.** Rejected. Every read would repeat the decode, the 404/405 order and the error mapping, and they drift. The first already differed from the API.
- **The table only when a second read arrives.** Rejected. Until then the recipe row has no exemplar that meets it, and the next lane copies the file, not the row: the drift ADR 0015 exists to stop.
- **A loopback read serving raw Board facts with no verb behind it** (`/local/agents/<effort>`, as the proposal drew it). Rejected. It puts the Mod link's agent list on HTTP as a second shape other programs depend on, which nothing versions, and the drill verb already has that list over `mod.sock`.
- **A named refusal mirroring the API exactly** (a code on the 409 only). Rejected. A loopback read's readers are programs, and a program branches on a code, never on a sentence.
- **Today's refusals** (a bare sentence, the status by its prefix). Rejected. A reworded message silently turns a 404 into a 409.
- **A dated amendment to ADR 0005 for each new read.** Rejected. Bernardo would see every ungated read before it exists, but only review would check that it is a verb's twin. A failing test is the stronger guard.
- **Keeping "one read" and forbidding a second.** Rejected. Everything new would have to go into the snapshot, whatever verb prints it.
- **The term "local read".** Rejected. "Loopback read" names the property that matters, who can reach it, and the code and ADR 0005 already say it.

## Consequences

- One build ticket in the drill effort builds the table, the named refusal and the suite. It touches `server/src/http/local.ts`, `liveSnapshot` in `server/src/compiler/snapshot.ts`, `command/src/verbs/show.ts` and the loopback tests in `test/seam1/34-show.test.ts`. Main charts it and its ownership.
- If decision ticket 07 (O2) makes verbs share one live-read helper, that helper returns the named refusal. This ADR does not decide O2.
- Whether `matt-board drill` gets a twin, `/local/drill/<effort>`, is for decision tickets 03 and 05. These rules cover it either way.
- The Claupit block keeps working: the path is unchanged, and it only shows a refusal's line.
- `matt-board docs` is unchanged. Agents never use the Board's HTTP (ADR 0005), so the agent docs name no loopback read.
- Carry-forward, not changed here: the API answers a missing effort with a bare 404 (`server/src/routes/effort.ts`), though the vocabulary has `not-found`.
- CONTEXT.md gains the term Loopback read.
