// An agent's kind (ADR 0033), as a chip: room, helper, Orch, lane or Reviewer
// (ROLE_WORDS).

import type { AgentRole } from "../generated/AgentRole";
import { ROLE_WORDS } from "../generated/words";
import { Chip } from "./Chip";

/** What each role means: the chip's title (CHIP-14). */
const ROLE_MEANINGS: Readonly<Record<AgentRole, string>> = {
  room: "Room: a Sub-session interviewing you on exactly one decision ticket",
  helper: "Helper: a native subagent with an agent id, not a Sub-session",
  orch: "Orch: a Sub-session main makes the orchestrator of one Group of build tickets",
  lane: "Lane: a Sub-session building exactly one build ticket on its own branch",
  reviewer:
    "Reviewer: a Sub-session confirming one ticket's verdicts on another provider than the one that wrote the work",
};

export function RoleChip({ role }: { readonly role: AgentRole }) {
  const words = ROLE_WORDS[role];
  return (
    <Chip title={ROLE_MEANINGS[role]} data-role={role}>
      {words}
    </Chip>
  );
}
