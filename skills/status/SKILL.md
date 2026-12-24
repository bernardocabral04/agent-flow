---
name: status
description: A read-only glance at one Agent Flow effort, without opening the Board. It shows what waits on Bernardo, the tickets and NEXT.
disable-model-invocation: true
argument-hint: "[effort id]"
---

# agent-flow:status

You print a **glance** at one effort and change nothing. The glance is read-only:
- you run `agent-flow show`, and the two lookups in step 1;
- you write no Record and no file;
- you message no thread;
- you never act on NEXT, which is main's job.

## 1. Find the effort

Use the first of these that names it:
1. the argument Bernardo typed;
2. the `effort` line of `agent-flow whoami`, when this conversation is a thread of an effort;
3. the `EFFORT:` line of the one notebook in this clone, `<root>/.scratch/*/INDEX.md`, when there is exactly one.

When none names it, ask Bernardo for the effort id in one line of plain text and end your turn.

## 2. Read the snapshot

Run `agent-flow show <effort>`. It prints the snapshot as the Board shows it.

If it fails, print its one stderr line verbatim and stop. A daemon that does not answer is not a main that is down. Say only what the line says.

## 3. Render

Render from the snapshot alone, in this order, and leave out a section that is empty:

```
EFFORT <id> — <title> — <Environment> — <phase, in the snapshot's words>
REQUIRES ATTENTION  <item> (<kind>, <ticket or room>) — waited <age>   (one line each, oldest first; or: nothing)
TICKETS             ticket | title | state | agents (provider, model) | the rest of its line (room, stopped by ask, drill)
NEXT                <verbatim>
```

- **REQUIRES ATTENTION** lists every item that Requires attention: a room waiting for a Send, main's asks (an FYI, a hard stop, a Consent ask, a Secret Card, the PR), a thread waiting on a permission prompt in T3, and an alarm. Each item keeps the Board's words and its age.
- **TICKETS** has one row per `ticket:` line of the snapshot, its parts in their columns. It keeps the snapshot's states and its queued reasons word for word, for example "waiting for a free Sub-session" or "waiting for the OpenAI lane slot".
- Copy the snapshot's words. Never reword a state, and never guess a field the snapshot lacks.

## No ETA

The glance has no ETA line. When Bernardo asks "how much longer", answer that main estimates it from its stage map, and that he should ask main in its own conversation.
