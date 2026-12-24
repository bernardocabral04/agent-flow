// One unit on the canvas: a model node, or a collapsed block (ADR 0007, 0028,
// 0033, 0036, 0049; spec "The effort page"). The exemplar of CHIP-3, CHIP-4,
// CHIP-6, CHIP-9, CHIP-12 and CHIP-15. Node text draws what the model serves
// and re-derives nothing (CHIP-3):
//
// - a ticket shows its Type badge (its Ticket type's icon in its hue, the
//   word its accessible name and tooltip) before its label, a stripe in the
//   type's hue down its left edge, then the agent that does or did its work,
//   then its title, then its state word and "needs you" in words while it
//   waits on Bernardo (CHIP-12), both plain text; the drill's diagnosis chip
//   (live with its age while its row asks main for an action, scrubbed as
//   main recorded it); a queued ticket's reason (the Sub-session cap, the
//   OpenAI lane slot, an overlap or an ask); its SHA and ADR, left to the
//   detail while a drill chip shows; and "other provider unavailable" on its
//   verdict;
// - every agent shows its provider's logo and model, with a speech bubble on
//   a Sub-session (`AgentModelMark`): a room, a lane, a Reviewer and a
//   helper on their ticket, main on its own node. A closed ticket draws its
//   last worker exactly as when live (ADR 0049). The top line gives way by
//   whole words, never cutting one: the extra agents (a Reviewer, helpers)
//   fold into one `+N` chip whose tooltip lists them, then the main agent's
//   bubble goes, then its model word, leaving its logo. The phone's rows
//   wrap instead and never step down;
// - a ghost (not recorded yet at a replayed moment) and a broken node show
//   none of a ticket's ordinary chips (CHIP-6): no badge, no stripe and no
//   agent; `TicketFoot` returns early for a ghost, and `NodeFoot` for a
//   broken node, which shows the broken chip and the claims it carries;
// - the PR shows its state word, `PR check failed: <reason>` in plain text
//   while the PR carries `checkFailed`, and a link opening it on GitHub;
// - main shows its state word, never ask content, never NEXT, never main's
//   live line;
// - a collapsed block shows its title, ticket count, Orch and rolled-up
//   state; pressing it opens the block.
//
// Every chip in a node takes CHIP-4's shape (`node`: the class `node-chip`,
// its text in `node-chip-text`, a `title` with the full text), so it gives
// way with an ellipsis inside the node's fixed `--node-w` by `--node-h`; only
// the state word and the node flags are plain text (CHIP-9). The node body is
// a <button> (Tab reaches it; Enter or Space selects); the PR's GitHub link
// sits beside it, never inside it.
//
// Ported from matt-board's `web/src/graph/Node.tsx`.

import { type CSSProperties, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { AttachedAgent } from "../generated/AttachedAgent";
import type { BlockBase } from "../generated/BlockBase";
import type { BrokenState } from "../generated/BrokenState";
import type { EpochMs } from "../generated/EpochMs";
import type { Group } from "../generated/Group";
import type { ModelNode } from "../generated/ModelNode";
import type { NodePhase } from "../generated/NodePhase";
import type { PlaceholderId } from "../generated/PlaceholderId";
import type { Stage } from "../generated/Stage";
import type { TicketNode } from "../generated/TicketNode";
import type { TicketType } from "../generated/TicketType";
import {
  JOIN,
  LABEL_JOIN,
  NEEDS_YOU,
  OTHER_PROVIDER_UNAVAILABLE,
  PHASE_WORDS,
  PR_CHECK_FAILED,
  ROLE_WORDS,
  SEND_QUEUED,
  SPACE,
  WITH_THE_ROOM,
} from "../generated/words";
import { AgentModelMark, type MarkFit } from "../ui/AgentModelMark";
import { BrokenChip } from "../ui/BrokenChip";
import { Chip } from "../ui/Chip";
import { DiagnosisChip, diagnosisShown } from "../ui/DiagnosisChip";
import { Dot } from "../ui/Dot";
import { Icon, type IconName } from "../ui/Icon";
import { QueuedChip } from "../ui/QueuedChip";
import { TicketTypeChip } from "../ui/TicketTypeChip";
import { nodeId, type PlacedUnit } from "./layout";

/** A SHA as a node prints it: its first seven characters. */
export const shortSha = (sha: string): string => sha.slice(0, 7);

/** One claim of a broken node: `orch:Orch-A ready 4be1d0c`. */
export function claimText(c: BrokenState["claims"][number]): string {
  return `${c.writer}${SPACE}${c.state}${c.sha === null ? "" : `${SPACE}${shortSha(c.sha)}`}`;
}

/** What separates two claims of a broken node. */
export const CLAIMS_JOIN = " ≠ ";

/** The ADR chip's text: its title, or the file's name. */
export function adrText(adr: NonNullable<TicketNode["adr"]>): string {
  return adr.title ?? adr.path.slice(adr.path.lastIndexOf("/") + 1);
}

/** The ADR chip's words before its title. */
export const ADR = "ADR";

/** A placeholder's words: its title, its foot, and its detail's heading. */
export const PLACEHOLDER_WORDS: Readonly<
  Record<PlaceholderId, { title: string; foot: string; heading: string }>
> = {
  "placeholder:build": {
    title: "Build tickets",
    foot: "after the tickets",
    heading: "Build tickets (to come)",
  },
  "placeholder:pr": {
    title: "Pull request",
    foot: "after the build",
    heading: "Pull request (to come)",
  },
};

/** A ghost's words: the ticket exists at the end but not yet at this moment. */
export const NOT_RECORDED_YET = "not recorded yet";

/** An agent's name and kind: `Lane-B1 · lane`. */
export function agentText(agent: Pick<AttachedAgent, "name" | "role">): string {
  return `${agent.name}${JOIN}${ROLE_WORDS[agent.role]}`;
}

/** The agents of a ticket, in the order its node draws them: its room or lane, its Reviewer, helpers. */
const ROLE_ORDER: Readonly<Record<AttachedAgent["role"], number>> = {
  room: 0,
  lane: 0,
  orch: 1,
  reviewer: 2,
  helper: 3,
};

/** `agents` in the node's order. */
export function orderedAgents(agents: readonly AttachedAgent[]): AttachedAgent[] {
  return [...agents].sort((a, b) => ROLE_ORDER[a.role] - ROLE_ORDER[b.role]);
}

/** One agent's mark: its provider's logo and model, the speech bubble on a Sub-session. */
export function AgentMark({
  agent,
  fit = "full",
  past = false,
}: {
  readonly agent: AttachedAgent;
  readonly fit?: MarkFit;
  /** The last worker of a ticket whose agents have detached (ADR 0049). */
  readonly past?: boolean;
}) {
  return (
    <span
      className="node-agent"
      data-agent={agent.name}
      data-role={agent.role}
      data-last-worker={past ? "" : undefined}
      title={agentText(agent)}
    >
      {agent.agent === null ? (
        <span className="node-agent-text">{agent.name}</span>
      ) : (
        <AgentModelMark agent={agent.agent} subSession={agent.subSession} fit={fit} node />
      )}
    </span>
  );
}

/** An agent in the `+N` chip's tooltip: `Reviewer-B1 · Reviewer: claude-opus-5-5`. */
function foldedText(agent: AttachedAgent): string {
  return agent.agent === null
    ? agentText(agent)
    : `${agentText(agent)}${LABEL_JOIN}${agent.agent.model}`;
}

/** What joins the agents the `+N` chip's tooltip lists. */
const FOLDED_JOIN = ", ";

/** The extra agents folded into one chip in CHIP-4's shape, its tooltip listing them (ADR 0049). */
function MoreAgents({ agents }: { readonly agents: readonly AttachedAgent[] }) {
  if (agents.length === 0) return null;
  return (
    <Chip
      tone="mark"
      node
      title={agents.map(foldedText).join(FOLDED_JOIN)}
      data-more-agents={agents.length}
    >
      +{agents.length}
    </Chip>
  );
}

/**
 * A ticket's agents as its top line draws them: the lead the daemon serves
 * (CHIP-3; past once its agents detached), then the others. Nothing on a
 * ghost or broken node (CHIP-6).
 */
export function topAgents(t: TicketNode): {
  main: AttachedAgent | null;
  past: boolean;
  extras: AttachedAgent[];
} {
  if (t.ghost || t.broken !== null) return { main: null, past: false, extras: [] };
  // `?? null`: a body from a Release before the field carries none (API-7).
  const lead = t.lead ?? null;
  const extras = orderedAgents(t.agents).filter(
    (a) => lead === null || lead.past || a.name !== lead.agent.name,
  );
  return { main: lead?.agent ?? null, past: lead?.past ?? false, extras };
}

/** The state words of a room with an outstanding Send of Bernardo's (ADR 0046; CHIP-17). */
const SEND_WORDS: ReadonlySet<string> = new Set([SEND_QUEUED, WITH_THE_ROOM]);

/** The state word and "needs you" in words (CHIP-12), as plain text; the model composes both. */
function StateWords({
  node,
}: {
  readonly node: Pick<TicketNode, "stateWord" | "stateText" | "needsYou">;
}) {
  // "needs you" alone while the recorded state is open or none (`node_state_text`). One run of
  // text that never gives way, so it reads as the model composed it: `claimed · needs you`.
  const alone = node.needsYou && node.stateText === NEEDS_YOU;
  return (
    <span className="node-words" title={node.stateText} data-node-words="">
      {alone ? null : (
        <span
          data-node-state={node.stateWord}
          // An outstanding Send's word is said in the working blue (ADR 0046).
          data-node-send={SEND_WORDS.has(node.stateWord) ? "" : undefined}
        >
          {node.stateWord}
        </span>
      )}
      {node.needsYou ? (
        <>
          {alone ? null : JOIN}
          <span className="node-needs-you" data-needs-you="">
            {NEEDS_YOU}
          </span>
        </>
      ) : null}
    </span>
  );
}

/** A ticket's foot: its state, then its chips (CHIP-4); a ghost's, its one line (CHIP-6). */
export function TicketFoot({ t, now }: { readonly t: TicketNode; readonly now: EpochMs }) {
  if (t.ghost) return <span className="node-quiet">{NOT_RECORDED_YET}</span>;
  const diagnosed = diagnosisShown(t.drill);
  const queued = t.drill?.queued ?? null;
  // While a drill chip shows, the SHA and the ADR are read in the detail, and the SHA while the
  // verdict's chip shows: the node has no room for all.
  const quiet = diagnosed || queued !== null;
  const sha = t.recorded?.sha ?? null;
  const unavailable = t.recorded?.otherProviderUnavailable ?? null;
  return (
    <>
      <StateWords node={t} />
      <DiagnosisChip row={t.drill} now={now} node />
      <QueuedChip reason={queued} node />
      {quiet || sha === null || unavailable !== null ? null : (
        <Chip tone="sha" node title={sha} data-sha={sha}>
          {shortSha(sha)}
        </Chip>
      )}
      {quiet || t.adr === null ? null : (
        <Chip tone="done" node title={`${ADR}${JOIN}${adrText(t.adr)}`} data-adr="">
          {ADR}
          {JOIN}
          {adrText(t.adr)}
        </Chip>
      )}
      <OtherProviderUnavailableChip reason={unavailable} node />
    </>
  );
}

/**
 * "other provider unavailable" on a verdict (ADR 0036): an inline chip of the
 * graph's (CHIP-15, B70's Q3), its title the reason the Record gives.
 */
export function OtherProviderUnavailableChip({
  reason,
  node = false,
}: {
  readonly reason: string | null;
  readonly node?: boolean;
}) {
  if (reason === null) return null;
  return (
    <Chip
      tone="outline"
      node={node}
      title={`${OTHER_PROVIDER_UNAVAILABLE}${LABEL_JOIN}${reason}`}
      data-other-provider-unavailable=""
    >
      {OTHER_PROVIDER_UNAVAILABLE}
    </Chip>
  );
}

/** The PR's check line while its last check failed: plain text, never a chip. */
export function PrCheckFailed({ reason }: { readonly reason: string | null }) {
  if (reason === null) return null;
  const text = `${PR_CHECK_FAILED}${LABEL_JOIN}${reason}`;
  return (
    <span className="node-flag node-flag-error" title={text} data-pr-check-failed="">
      <span className="node-flag-text">{text}</span>
    </span>
  );
}

/** A node's foot: broken first (CHIP-6), then by its kind. */
export function NodeFoot({ node, now }: { readonly node: ModelNode; readonly now: EpochMs }) {
  if (node.broken !== null) {
    const claims = node.broken.claims.map(claimText).join(CLAIMS_JOIN);
    return (
      <>
        <BrokenChip node error={node.broken.error} />
        {claims === "" ? null : (
          <span className="node-claims" title={claims} data-claims="">
            {claims}
          </span>
        )}
      </>
    );
  }
  switch (node.type) {
    case "ticket":
      return <TicketFoot t={node} now={now} />;
    case "pr":
      return (
        <>
          <StateWords node={node} />
          {node.ghost ? null : <PrCheckFailed reason={node.pr?.checkFailed ?? null} />}
        </>
      );
    case "main":
    case "spec":
      return <StateWords node={node} />;
    case "placeholder":
      return <span className="node-quiet">{PLACEHOLDER_WORDS[node.id].foot}</span>;
  }
}

/** A node's mark and its words in the top line. */
export function nodeMark(node: ModelNode): { icon: IconName | null; text: string } {
  switch (node.type) {
    case "main":
      return { icon: null, text: "main" };
    case "spec":
      return { icon: "file-text", text: "spec" };
    case "pr":
      return { icon: "git-pull-request", text: "pull request" };
    case "placeholder":
      return { icon: null, text: "to come" };
    case "ticket":
      return { icon: null, text: node.label };
  }
}

/** A node's title. */
export function nodeTitle(node: ModelNode, effortTitle: string): string {
  switch (node.type) {
    case "main":
      return effortTitle;
    case "spec":
      return "Spec";
    case "pr":
      return "Pull request";
    case "placeholder":
      return PLACEHOLDER_WORDS[node.id].title;
    case "ticket":
      return node.title;
  }
}

/** How far a node's top line has given way, from 0 (in full) to 3 (the main agent's logo alone). */
type GiveWay = 0 | 1 | 2 | 3;

/** The main agent's mark at each step: in full until its bubble goes (2), then its word (3). */
const MAIN_FIT: Readonly<Record<GiveWay, MarkFit>> = {
  0: "full",
  1: "full",
  2: "no-bubble",
  3: "logo",
};

/** The agents a node's top line draws: main's own model, or a ticket's agents at `step`. */
export function NodeAgents({
  node,
  step = 0,
}: {
  readonly node: ModelNode;
  readonly step?: GiveWay;
}) {
  if (node.type === "main") {
    return node.agent === null ? null : (
      <span className="node-agent" data-agent="main" data-role="main">
        <AgentModelMark agent={node.agent} node />
      </span>
    );
  }
  if (node.type !== "ticket") return null;
  const { main, past, extras } = topAgents(node);
  return (
    <>
      {main === null ? null : <AgentMark agent={main} fit={MAIN_FIT[step]} past={past} />}
      {step === 0 ? (
        extras.map((a) => <AgentMark key={a.name} agent={a} />)
      ) : (
        <MoreAgents agents={extras} />
      )}
    </>
  );
}

/** A ticket's Ticket type, as its badge and stripe draw it; none on a ghost or broken node. */
export function stripeType(node: ModelNode): TicketType | null {
  if (node.type !== "ticket" || node.ghost || node.broken !== null) return null;
  // `?? null`: a body from a Release before the field carries none (API-7).
  return node.typeBadge ?? null;
}

/**
 * What a top line's give-way restarts on: everything it draws whose width can
 * change, its Type badge and each agent's name, model, bubble and pastness.
 */
function topKey(node: ModelNode): string {
  if (node.type !== "ticket") return node.type;
  const { main, past, extras } = topAgents(node);
  const agents = (main === null ? extras : [main, ...extras]).map(
    (a) => `${a.name}:${a.agent?.model ?? ""}:${a.subSession}`,
  );
  return [stripeType(node) ?? "", String(past), ...agents].join(" ");
}

/**
 * Counts the shipped fonts' load while they are still loading: a top line
 * measured before they swap in steps down again from in full.
 */
function useFontsLoaded(on: boolean): number {
  const [loads, setLoads] = useState(0);
  useEffect(() => {
    if (!on || document.fonts.status === "loaded") return;
    let live = true;
    void document.fonts.ready.then(() => {
      if (live) setLoads((n) => n + 1);
    });
    return () => {
      live = false;
    };
  }, [on]);
  return loads;
}

/**
 * A node's top line: its Type badge, its mark, its agents. With `fit`, a
 * ticket's steps down after layout until it fits the node, one whole word at
 * a time (ADR 0049); without (the phone), it wraps. Main's, the spec's and
 * the PR's never step down.
 */
function NodeTop({ node, fit }: { readonly node: ModelNode; readonly fit: boolean }) {
  const ref = useRef<HTMLSpanElement>(null);
  const [step, setStep] = useState<GiveWay>(0);
  const fits = fit && node.type === "ticket";
  useLayoutEffect(() => {
    const top = ref.current;
    if (!fits || top === null || step === 3) return;
    if (top.scrollWidth > top.clientWidth) setStep((step + 1) as GiveWay);
  }, [fits, step]);
  const mark = nodeMark(node);
  return (
    <span ref={ref} className="node-top" data-give-way={fits ? step : undefined}>
      <TicketTypeChip type={stripeType(node)} badge />
      <span className="node-mark">
        {mark.icon === null ? null : <Icon name={mark.icon} size="chip" />}
        {mark.text}
      </span>
      <NodeAgents node={node} step={fits ? step : 0} />
    </span>
  );
}

/** A node's three lines, on the canvas and on the phone: its mark and agents, its title, its foot. */
export function NodeLines({
  node,
  effortTitle,
  now,
  fit = true,
}: {
  readonly node: ModelNode;
  readonly effortTitle: string;
  readonly now: EpochMs;
  /** The canvas's fixed node: a ticket's top line gives way; the phone's row wraps instead. */
  readonly fit?: boolean;
}) {
  const fonts = useFontsLoaded(fit);
  return (
    <>
      <NodeTop key={`${topKey(node)}#${fonts}`} node={node} fit={fit} />
      <span className="node-title">{nodeTitle(node, effortTitle)}</span>
      <span className="node-foot">
        <NodeFoot node={node} now={now} />
      </span>
    </>
  );
}

/** The classes every unit shares: its phase (or ghost), broken, selected. */
function unitClass(base: string, phase: NodePhase | null, extra: Record<string, boolean>): string {
  return [
    "node",
    base,
    `node-${phase ?? "none"}`,
    ...Object.entries(extra)
      .filter(([, on]) => on)
      .map(([c]) => c),
  ].join(" ");
}

/** A unit's place on the canvas (React style props). */
const boxStyle = (u: PlacedUnit): CSSProperties => ({
  left: u.x,
  top: u.y,
  width: u.w,
  height: u.h,
});

export interface GraphNodeProps {
  readonly node: ModelNode;
  readonly unit: PlacedUnit;
  readonly effortTitle: string;
  /** Now, on the serving daemon's clock: the drill chip's age. */
  readonly now: EpochMs;
  readonly selected: boolean;
  readonly onSelect: () => void;
  readonly onFocus: () => void;
}

export function GraphNode({
  node,
  unit,
  effortTitle,
  now,
  selected,
  onSelect,
  onFocus,
}: GraphNodeProps) {
  const id = nodeId(node);
  const pr = node.type === "pr" && !node.ghost ? node.pr : null;
  const cls = unitClass(`node-${node.type}`, node.ghost ? null : node.phase, {
    "node-ghost": node.ghost,
    "node-broken-box": node.broken !== null,
    "node-attention": node.attention && !node.ghost,
    "node-selected": selected,
    "node-has-link": pr !== null,
  });
  return (
    <div
      className={cls}
      style={boxStyle(unit)}
      data-node={id}
      data-phase={node.ghost ? undefined : node.phase}
      data-ghost={node.ghost ? "" : undefined}
      data-type-stripe={stripeType(node) ?? undefined}
    >
      <button
        type="button"
        className="node-body"
        data-node-body=""
        aria-pressed={selected}
        onClick={onSelect}
        onFocus={onFocus}
      >
        <NodeLines node={node} effortTitle={effortTitle} now={now} />
      </button>
      {pr === null ? null : (
        <a
          className="node-link"
          href={pr.url}
          target="_blank"
          rel="noopener noreferrer"
          referrerPolicy="no-referrer"
          aria-label="Open the pull request on GitHub"
          title={pr.url}
          onFocus={onFocus}
          data-pr-link=""
        >
          <Icon name="arrow-up-right" size="chip" />
        </a>
      )}
    </div>
  );
}

/** A collapsible block: the decisions block, a Group or a Stage. */
export type Block = BlockBase | Group | Stage;

/** A block's spoken and shown title: the Group's title (or its Orch), the Stage's name, or "Decisions". */
export function blockTitle(block: Block): string {
  if ("orch" in block) return block.title ?? block.orch;
  if ("name" in block) return block.name;
  return "Decisions";
}

/** What kind of block. */
export function blockKind(block: Block): string {
  return "orch" in block ? "Group" : "name" in block ? "Stage" : "Decisions";
}

/** `1 ticket`, `3 tickets`. */
export function ticketCount(n: number): string {
  return `${n}${SPACE}${n === 1 ? "ticket" : "tickets"}`;
}

/** A block's rolled-up state in words. */
export function blockStateText(block: Block): string {
  return block.state === null ? "none yet" : PHASE_WORDS[block.state];
}

export interface BlockNodeProps {
  readonly block: Block;
  readonly unit: PlacedUnit;
  readonly attention: boolean;
  readonly onExpand: () => void;
  readonly onFocus: () => void;
}

export function BlockNode({ block, unit, attention, onExpand, onFocus }: BlockNodeProps) {
  const n = unit.members.length;
  const group = "orch" in block ? block : null;
  return (
    <div
      className={unitClass("node-block", block.state, { "node-attention": attention })}
      style={boxStyle(unit)}
      data-block={block.key}
    >
      <button
        type="button"
        className="node-body"
        data-block-body=""
        aria-expanded={false}
        aria-label={`${blockKind(block)} ${blockTitle(block)}: ${ticketCount(n)}, ${blockStateText(block)}${attention ? `${JOIN}${NEEDS_YOU}` : ""}; expand`}
        onClick={onExpand}
        onFocus={onFocus}
      >
        <span className="node-top">
          <span className="node-mark">{ticketCount(n)}</span>
          {group?.orchAgent == null ? null : <AgentMark agent={group.orchAgent} />}
        </span>
        <span className="node-title">{blockTitle(block)}</span>
        <span className="node-foot">
          <Dot state={block.state} />
          <span className="node-words" data-node-words="">
            {blockStateText(block)}
            {attention ? (
              <>
                {JOIN}
                <span className="node-needs-you" data-needs-you="">
                  {NEEDS_YOU}
                </span>
              </>
            ) : null}
          </span>
          <Icon name="chevron-down" size="chip" />
        </span>
      </button>
    </div>
  );
}
