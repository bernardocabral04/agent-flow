// The model behind an agent (ADR 0028): its provider's logo, then the model
// ("Opus 5.5", "gpt-6.2-sol"), and a speech-bubble icon on a Sub-session (an
// agent with a conversation Bernardo can open). On every agent of the graph,
// in the Orch's Group header, the node detail and the room header.
//
// A Claude model id (`claude-opus-5-5`) reads as its family and version
// (`Opus 5.5`); any other id reads as it is. The id itself is the title and
// `data-agent-model`.
//
// On a graph node's top line the mark gives way by whole words (ADR 0049):
// its speech bubble goes first, then its model word, leaving its logo. Its
// title says it all at every step, the Sub-session included.

import type { AgentModel } from "../generated/AgentModel";
import { JOIN, PROVIDER_WORDS, SPACE } from "../generated/words";
import { Chip } from "./Chip";
import { Icon } from "./Icon";
import { ProviderMark } from "./ProviderMark";

/** A model id as the Board prints it: `claude-opus-5-5` → `Opus 5.5`; any other as it is. */
export function modelText(model: string): string {
  const claude = /^claude-([a-z]+)-(\d+)-(\d+)$/.exec(model);
  if (claude === null) return model;
  const [, family = "", major = "", minor = ""] = claude;
  return `${family.charAt(0).toUpperCase()}${family.slice(1)}${SPACE}${major}.${minor}`;
}

/** How much of the mark shows (ADR 0049): in full, without its speech bubble, or its logo alone. */
export type MarkFit = "full" | "no-bubble" | "logo";

export interface AgentModelMarkProps {
  readonly agent: AgentModel;
  /** A Sub-session: the speech bubble after the model. */
  readonly subSession?: boolean;
  /** In a graph node: CHIP-4's shape. */
  readonly node?: boolean;
  /** How far it has given way in a graph node's top line; in full by default. */
  readonly fit?: MarkFit;
}

export function AgentModelMark({
  agent,
  subSession = false,
  node = false,
  fit = "full",
}: AgentModelMarkProps) {
  const title = `${PROVIDER_WORDS[agent.provider]}: ${agent.model}${subSession ? `${JOIN}a Sub-session with a conversation` : ""}`;
  return (
    <Chip tone="mark" node={node} title={title} data-agent-model={agent.model}>
      <ProviderMark provider={agent.provider} size="chip" />
      {fit === "logo" ? null : modelText(agent.model)}
      {subSession && fit === "full" ? (
        <Icon name="message-square" size="chip" label="Sub-session" className="agent-sub" />
      ) : null}
    </Chip>
  );
}
