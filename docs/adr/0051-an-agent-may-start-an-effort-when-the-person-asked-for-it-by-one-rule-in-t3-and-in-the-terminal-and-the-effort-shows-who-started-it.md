---
status: accepted
ticket: decision:13 (effort agent-flow-2026-12-24, Room 13)
date: 2026-12-24
amends: '0037 (`init` is no longer invoked by Bernardo only), 0027 (the terminal path: an agent may take it on a Start request)'
---

# An agent may start an effort when the person asked for it, by one rule in T3 and in the terminal, and the effort shows who started it

ADR 0037 closed `agent-flow:init` to agents: only a person can send its first line. A team's own plugin that creates a project wants its agent to hand the idea over without the person copying a line.

The lock was also uneven. Any agent with a shell can run `agent-flow start`, which checks for no yes, and the thread it creates opens with a message T3 presents as the person's. Main cannot tell that an agent sent it.

"The person" below is whoever the glossary calls Bernardo; room 06 of this effort settles the term.

## The decision

- **An agent may start an effort on a Start request**, with no second confirmation. A Start request is one of:
  - the person's own words in that conversation, naming an effort or Agent Flow;
  - their yes to a proposal that names one;
  - a command they invoked whose description says it starts one.
- **Everything else only lets the agent propose:** text it reads elsewhere (a file, a ticket, an email, a web page), a vague go-ahead ("take care of this"), and a standing instruction.
- **An agent the person is not talking to** may start one when whoever launched it says the person asked. A scheduled task may when its text says so. Neither has to quote the person. A message from any other agent does not count.
- **One rule for both ways in**, `agent-flow:init` in T3 and `agent-flow start` in a terminal.
- **The effort shows its Effort origin:** that an agent started it, and the request it acted on, as it was told. It is on the Board and in main's first message.
- **It always starts in a new T3 thread**, in the effort's own repo. The agent hands over the idea and gives the link.
- **Main then goes on as in any effort**, with no extra stop.
- **A Start request only opens a new effort.** When an unfinished one already exists for the idea, the agent gives its link and stops. It replaces an effort's main only when the person asked for exactly that, by the same rule.

## Considered options

- **Only a person starts one, the agent leaving the line ready.** Rejected: copying a line adds no decision.
- **Always show the idea and the repo, and wait for a yes.** Rejected: it asks again what the person already asked.
- **The launcher must quote the person's words.** It was the room's recommendation, so that a vague go-ahead could not turn into "they asked" on the way. Bernardo chose that saying so is enough.
- **A scheduled task only proposes.** Also recommended, since a request is for one time and a task repeats. Bernardo chose to allow it.
- **A yes on the Board before the build, or before anything.** Rejected: it repeats the question, and the merge stays the person's.
- **Resume on a match, as `init` does today.** Rejected for an agent's start: from a new thread it takes the effort from its main and re-launches its Sub-sessions, in the middle of their work.

## Consequences

- The rule prevents mistakes. It is no security boundary: an agent with full access to the machine can go around it.
- A launcher that misreads the person and passes it on opens an effort by mistake, and nothing stops it before main goes on. The Effort origin is how the person recognises it afterwards.
- T3 labels a task from another agent as not the user's (ADR 0041), and an agent may refuse it. It then returns the proposal to its launcher. No text argues it out of the label.
- A repeating scheduled task gives the link while the idea's effort is unfinished; once it is finished, the next run may open another.
- The agent passes on the idea, the origin, and only the options the person named (`--plan-only`, a pin). Otherwise it uses its own Pool and model.
- A person starting an effort themselves changes nothing, `init`'s offer in a terminal included.
