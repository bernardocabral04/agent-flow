// "via conversation" (ADR 0028; VIA_CONVERSATION): an answer Bernardo typed in
// the agent's conversation in T3, not on the Board.

import { VIA_CONVERSATION } from "../generated/words";
import { Chip } from "./Chip";

export function ViaConversationChip() {
  return (
    <Chip title="Answered in the conversation, in T3" data-via-conversation="">
      {VIA_CONVERSATION}
    </Chip>
  );
}
