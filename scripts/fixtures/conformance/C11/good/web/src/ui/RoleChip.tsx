// An agent's kind as a chip (CHIP-14): the word, its meaning, its data-*.
import type { AgentRole } from "../generated/AgentRole";
import { ROLE_WORDS } from "../generated/words";
import { Chip } from "./Chip";

/** What each kind means: the chip's title. */
const MEANINGS: Readonly<Record<AgentRole, string>> = {
  orch: "directs a Group's lanes",
  reviewer: "reviews a lane's diff",
};

export interface RoleChipProps {
  readonly role: AgentRole;
}

export function roleTone(role: AgentRole): string {
  return role === "orch" ? "working" : "outline";
}

export function RoleChip({ role }: RoleChipProps) {
  return (
    <Chip tone={roleTone(role)} title={MEANINGS[role]} data-role={role}>
      {ROLE_WORDS[role]}
    </Chip>
  );
}
