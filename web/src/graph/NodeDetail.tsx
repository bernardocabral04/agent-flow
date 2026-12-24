// The selected node's detail (ADR 0007, 0028, 0033, 0036; spec "The effort
// page"; stories 52, 53, 55, 58, 62, 63): what the node shows, in full.
//
// - A ticket: its state (the state chip, or the broken chip and its claims;
//   a ghost keeps its own words), its Ticket type's full tag and its room's
//   kind chip (ADR 0049; its kind, decision or build, when it has no type),
//   pin, each attached agent, blockers, what it unblocks, SHA, ADR, the
//   verdict's "other provider unavailable", the asks that stop it, its note
//   and Documents, the room's link, then the
//   drill's whole row (and its Reviewer's): the diagnosis (its chip while the
//   row asks main for an action, else the word; never the chip on a broken
//   node), a queued ticket's reason, the rung, the reason, the action asked
//   and the stray paths; under the Scrubber, what main recorded and when.
// - Each agent: its provider's logo and model with the speech bubble on a
//   Sub-session, its name, kind, harness and liveness, who launched it, its
//   branch, and "Open in T3". For a lane, an Orch and a Reviewer the link is
//   marked read-only, with the reminder that anything typed there goes to
//   its launcher as a QUESTION (ADR 0028, 0036).
// - Main: its state, model, harness, liveness, "Open in T3", main's live
//   line (live only), the Orchs it launched, its Documents and the effort's
//   own drill row. Never ask content, never NEXT.
// - The PR: its state, `PR check failed: <reason>` while set, and its link
//   to GitHub; nothing here sends.
//
// A blocker or unblocked ticket selects that node. Ported from matt-board's
// `web/src/graph/NodeDetail.tsx`.

import type { AttachedAgent } from "../generated/AttachedAgent";
import type { DocumentRef } from "../generated/DocumentRef";
import type { DrillRowView } from "../generated/DrillRowView";
import type { EffortId } from "../generated/EffortId";
import type { EffortModel } from "../generated/EffortModel";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { EpochMs } from "../generated/EpochMs";
import type { MainNode } from "../generated/MainNode";
import type { ModelNode } from "../generated/ModelNode";
import type { NodeId } from "../generated/NodeId";
import type { PastAgent } from "../generated/PastAgent";
import type { PrNode } from "../generated/PrNode";
import type { TicketNode } from "../generated/TicketNode";
import { JOIN, STALLED_CAUSE_WORDS } from "../generated/words";
import { pathOf } from "../router";
import { effortName } from "../shell/efforts";
import { ShellLink } from "../shell/ShellLink";
import { AgentModelMark } from "../ui/AgentModelMark";
import { Button } from "../ui/Button";
import { Chip } from "../ui/Chip";
import { DiagnosisChip, diagnosisShown } from "../ui/DiagnosisChip";
import { Dot } from "../ui/Dot";
import { HarnessChip } from "../ui/HarnessChip";
import { Icon } from "../ui/Icon";
import { LivenessChip } from "../ui/LivenessChip";
import { type NodeState, NodeStateChip } from "../ui/NodeStateChip";
import { OpenInT3 } from "../ui/OpenInT3";
import { QueuedChip } from "../ui/QueuedChip";
import { ReadOnlyChip, ThreadReadOnlyChip } from "../ui/ReadOnlyChip";
import { RoleChip } from "../ui/RoleChip";
import { RoomKindChip } from "../ui/RoomKindChip";
import { TicketTypeChip } from "../ui/TicketTypeChip";
import { timeText } from "../ui/time";
import { mainLineText } from "../views/effort/LiveLine";
import { nodeId } from "./layout";
import {
  ADR,
  adrText,
  agentText,
  claimText,
  NOT_RECORDED_YET,
  OtherProviderUnavailableChip,
  orderedAgents,
  PLACEHOLDER_WORDS,
  PrCheckFailed,
  shortSha,
} from "./Node";

/** Where the detail's links go. */
interface Where {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
}

export interface NodeDetailProps extends Where {
  readonly model: EffortModel;
  readonly node: ModelNode;
  readonly onSelect: (id: NodeId) => void;
  readonly onClose: () => void;
}

/** The roles whose thread is read-only to Bernardo: what he types goes to the launcher as a QUESTION. */
const READ_ONLY_ROLES: ReadonlySet<AttachedAgent["role"]> = new Set(["lane", "orch", "reviewer"]);

/** Whether an agent's "Open in T3" is read-only (ADR 0028, 0036). */
export function t3ReadOnly(role: AttachedAgent["role"]): boolean {
  return READ_ONLY_ROLES.has(role);
}

/** A ticket's label and title: `B4 · Wire`. */
function labelled(label: string, title: string): string {
  return title === "" ? label : `${label}${JOIN}${title}`;
}

/** An agent's "Open in T3", live only; read-only for a lane, an Orch and a Reviewer. */
function AgentThread({
  link,
  name,
  readOnly,
  launcher,
}: {
  readonly link: string | null;
  readonly name: string;
  readonly readOnly: boolean;
  readonly launcher: string;
}) {
  if (link === null) return null;
  return (
    <div className="detail-t3" data-t3={name} data-t3-read-only={readOnly ? "" : undefined}>
      <OpenInT3
        link={link}
        thread={`${name}'s thread`}
        className="detail-t3-link"
        data-t3-link=""
      />
      {readOnly ? (
        <>
          <ThreadReadOnlyChip />
          <p className="detail-t3-note" data-t3-note="">
            Anything you type there goes to {launcher} as a QUESTION.
          </p>
        </>
      ) : null}
    </div>
  );
}

/** One attached agent, in full. */
function AgentEntry({ agent }: { readonly agent: AttachedAgent }) {
  // Who launched it: the Record that attached it, as served (`main`, `orch:<name>`).
  const launcher = agent.writer;
  return (
    <li className="detail-agent" data-agent={agent.name} data-role={agent.role}>
      <div className="detail-agent-head">
        {agent.agent === null ? null : (
          <AgentModelMark agent={agent.agent} subSession={agent.subSession} />
        )}
        <span className="detail-agent-name">{agent.name}</span>
      </div>
      <div className="detail-chips">
        <RoleChip role={agent.role} />
        <HarnessChip harness={agent.harness} />
        <LivenessChip liveness={agent.liveness} />
      </div>
      <dl className="detail-fields detail-agent-fields">
        <dt>Launched by</dt>
        <dd data-detail-field="launched-by" data-agent-launcher="">
          {launcher}
        </dd>
        {agent.branch === null ? null : (
          <>
            <dt>Branch</dt>
            <dd data-detail-field="branch">
              <Icon name="git-branch" />
              <code data-agent-branch="">{agent.branch}</code>
              {agent.base === null ? null : <span className="detail-quiet">from {agent.base}</span>}
            </dd>
          </>
        )}
      </dl>
      <AgentThread
        link={agent.t3}
        name={agent.name}
        readOnly={t3ReadOnly(agent.role)}
        launcher={launcher}
      />
    </li>
  );
}

/** An agent attached earlier and since detached. */
function PastEntry({ agent, now }: { readonly agent: PastAgent; readonly now: EpochMs }) {
  return (
    <li className="detail-agent detail-agent-past" data-past-agent={agent.name}>
      <div className="detail-agent-head">
        {agent.agent === null ? null : <AgentModelMark agent={agent.agent} />}
        <span className="detail-agent-name">{agentText(agent)}</span>
        <span className="detail-quiet">detached {timeText(agent.until, now)}</span>
      </div>
    </li>
  );
}

/** A list of ticket buttons, each selecting its node. */
function TicketRefs({
  model,
  ids,
  none,
  onSelect,
}: {
  readonly model: EffortModel;
  readonly ids: readonly string[];
  readonly none: string;
  readonly onSelect: (id: NodeId) => void;
}) {
  if (ids.length === 0) return <span className="detail-quiet">{none}</span>;
  return (
    <>
      {ids.map((id) => {
        const n = model.nodes.find((x) => nodeId(x) === id);
        const text = n?.type === "ticket" ? labelled(n.label, n.title) : id;
        return (
          <Button
            key={id}
            size="sm"
            variant="ghost"
            onClick={() => onSelect(id)}
            data-ticket-ref={id}
          >
            <Dot state={n === undefined || n.ghost ? null : n.phase} />
            {text}
          </Button>
        );
      })}
    </>
  );
}

/** A Document's Board path. */
function documentPath(where: Where, d: Pick<DocumentRef, "ticket" | "document">): string {
  return pathOf({
    view: "document",
    environment: where.environment,
    effort: where.effort,
    ticket: d.ticket,
    document: d.document,
  });
}

function Documents({ where, docs }: { readonly where: Where; readonly docs: DocumentRef[] }) {
  if (docs.length === 0) return <span className="detail-quiet">none</span>;
  return (
    <ul className="detail-docs">
      {docs.map((d) => (
        <li key={`${d.ticket}/${d.document}`}>
          <ShellLink className="detail-doc" to={documentPath(where, d)} data-document={d.document}>
            <Icon name="file-text" />
            {`${d.ticket}${JOIN}${d.document}`}
          </ShellLink>
        </li>
      ))}
    </ul>
  );
}

/** The state chip, or the broken chip and its claims, or a ghost's words. */
function StateChips({ node }: { readonly node: NodeState & { readonly ghost: boolean } }) {
  if (node.broken !== null) {
    return (
      <>
        <NodeStateChip node={node} />
        {node.broken.claims.map((c) => (
          <Chip key={`${c.writer}-${c.at}`} title={c.writer} data-claim="">
            {claimText(c)}
          </Chip>
        ))}
      </>
    );
  }
  if (node.ghost) return <Chip data-ghost="">{NOT_RECORDED_YET} at this moment</Chip>;
  return <NodeStateChip node={node} />;
}

/** The drill's whole row for a subject: what the drill says, and what it asks of main. */
function DrillFields({
  row,
  title,
  chip,
  now,
}: {
  readonly row: DrillRowView | null;
  readonly title: string;
  readonly chip: boolean;
  readonly now: EpochMs;
}) {
  if (row === null) return null;
  const recorded = row.recordedAt === null ? null : timeText(row.recordedAt, now);
  return (
    <section
      className="detail-drill"
      aria-label={title}
      data-drill-row={row.diagnosis}
      data-drill-subject={row.subject}
    >
      <h3 className="detail-drill-head" data-drill-heading="">
        {recorded === null ? title : `${title}${JOIN}as main recorded it at ${recorded}`}
      </h3>
      <dl className="detail-fields">
        <dt>Diagnosis</dt>
        <dd data-detail-field="diagnosis">
          {chip && diagnosisShown(row) ? (
            <DiagnosisChip row={row} now={now} />
          ) : (
            <code data-diagnosis-word="">{row.diagnosis}</code>
          )}
        </dd>
        {row.queued === null ? null : (
          <>
            <dt>Queued</dt>
            <dd data-detail-field="queued">
              <QueuedChip reason={row.queued} />
            </dd>
          </>
        )}
        {row.stalled === null ? null : (
          <>
            <dt>Stalled</dt>
            <dd data-detail-field="stalled">{STALLED_CAUSE_WORDS[row.stalled]}</dd>
          </>
        )}
        {row.rung === null ? null : (
          <>
            <dt>Ladder</dt>
            <dd data-detail-field="ladder">rung {row.rung}</dd>
          </>
        )}
        <dt>Why</dt>
        <dd data-detail-field="why" data-drill-reason="">
          {row.reason}
        </dd>
        {recorded === null ? (
          <>
            <dt>Main's action</dt>
            <dd data-detail-field="action" data-drill-action="">
              {row.action ?? <span className="detail-quiet">none</span>}
            </dd>
          </>
        ) : null}
        {row.strays.length === 0 ? null : (
          <>
            <dt>Stray paths</dt>
            <dd data-detail-field="stray-paths">
              {row.strays.map((p) => (
                <code key={p}>{p}</code>
              ))}
            </dd>
          </>
        )}
      </dl>
    </section>
  );
}

function RoomLink({ where, t }: { readonly where: Where; readonly t: TicketNode }) {
  const room = t.room;
  if (room === null || t.ghost) return null;
  const to = pathOf({
    view: "room",
    environment: where.environment,
    effort: where.effort,
    room: room.room,
  });
  return (
    <div className="detail-room">
      <ShellLink
        className={room.readOnly === null ? "btn btn-default btn-sm" : "detail-doc"}
        to={to}
        data-room-link={room.room}
      >
        {room.readOnly === null ? "Open room" : `Room ${room.label}`}
        <Icon name="arrow-right" />
      </ShellLink>
      <ReadOnlyChip reason={room.readOnly} />
    </div>
  );
}

function TicketBody({
  where,
  model,
  t,
  now,
  onSelect,
}: {
  readonly where: Where;
  readonly model: EffortModel;
  readonly t: TicketNode;
  readonly now: EpochMs;
  readonly onSelect: (id: NodeId) => void;
}) {
  const sha = t.recorded?.sha ?? null;
  const unavailable = t.recorded?.otherProviderUnavailable ?? null;
  const adrDoc =
    t.adr?.document == null ? undefined : t.documents.find((d) => d.document === t.adr?.document);
  return (
    <>
      <dl className="detail-fields">
        <dt>State</dt>
        <dd data-detail-field="state">
          <StateChips node={t} />
        </dd>
        <dt>Type</dt>
        <dd data-detail-field="type">
          {t.typeBadge == null ? <span data-detail-type="">{t.kind}</span> : null}
          <TicketTypeChip type={t.typeBadge} />
          <RoomKindChip kind={t.roomKind} />
        </dd>
        {t.pin === null ? null : (
          <>
            <dt>Pinned to</dt>
            <dd data-detail-field="pinned-to" data-pin="">
              <AgentModelMark agent={t.pin} />
            </dd>
          </>
        )}
        <dt>Blocked by</dt>
        <dd data-detail-field="blocked-by">
          <TicketRefs
            model={model}
            ids={t.blockers}
            none="none · hangs off main"
            onSelect={onSelect}
          />
        </dd>
        <dt>Unblocks</dt>
        <dd data-detail-field="unblocks">
          <TicketRefs model={model} ids={t.unblocks} none="nothing yet" onSelect={onSelect} />
        </dd>
        {sha === null ? null : (
          <>
            <dt>{t.recorded?.state === "merged" ? "Merge SHA" : "SHA"}</dt>
            <dd data-detail-field="sha">
              <Chip tone="sha" title={sha} data-sha={sha}>
                {shortSha(sha)}
              </Chip>
            </dd>
          </>
        )}
        {t.adr === null ? null : (
          <>
            <dt>{ADR}</dt>
            <dd data-detail-field="adr" data-detail-adr="">
              {adrDoc === undefined ? (
                <Chip tone="done" title={t.adr.path}>
                  {adrText(t.adr)}
                </Chip>
              ) : (
                <ShellLink className="detail-doc" to={documentPath(where, adrDoc)}>
                  {adrText(t.adr)}
                </ShellLink>
              )}
            </dd>
          </>
        )}
        {unavailable === null ? null : (
          <>
            <dt>Verdict</dt>
            <dd data-detail-field="verdict">
              <OtherProviderUnavailableChip reason={unavailable} />
              <span data-other-provider-reason="">{unavailable}</span>
            </dd>
          </>
        )}
        {t.asks.length === 0 ? null : (
          <>
            <dt>Stopped by</dt>
            <dd data-detail-field="stopped-by" data-detail-asks="">
              {t.asks.map((n) => (
                <span key={n}>ask {n}</span>
              ))}
            </dd>
          </>
        )}
        {t.recorded?.note == null ? null : (
          <>
            <dt>Note</dt>
            <dd data-detail-field="note">{t.recorded.note}</dd>
          </>
        )}
        <dt>Documents</dt>
        <dd data-detail-field="documents">
          <Documents where={where} docs={t.documents} />
        </dd>
      </dl>
      <h3 className="detail-section">Agents</h3>
      {t.agents.length === 0 && t.pastAgents.length === 0 ? (
        <p className="detail-quiet">none attached</p>
      ) : (
        <ul className="detail-agents" data-detail-agents="" aria-label="Agents">
          {orderedAgents(t.agents).map((a) => (
            <AgentEntry key={a.name} agent={a} />
          ))}
          {t.pastAgents.map((a) => (
            <PastEntry key={`${a.name}-${a.until}`} agent={a} now={now} />
          ))}
        </ul>
      )}
      {t.broken === null ? null : <p className="detail-error">{t.broken.error}</p>}
      <RoomLink where={where} t={t} />
      {t.ghost ? null : (
        <>
          <DrillFields row={t.drill} title="Drill" chip={t.broken === null} now={now} />
          <DrillFields
            row={t.reviewerDrill}
            title="Drill: its Reviewer"
            chip={t.broken === null}
            now={now}
          />
        </>
      )}
    </>
  );
}

function MainBody({
  where,
  model,
  main,
  now,
}: {
  readonly where: Where;
  readonly model: EffortModel;
  readonly main: MainNode;
  readonly now: EpochMs;
}) {
  const harness = main.address?.harness ?? null;
  return (
    <>
      <dl className="detail-fields">
        <dt>State</dt>
        <dd data-detail-field="state">
          <StateChips node={main} />
        </dd>
        <dt>Agent</dt>
        <dd data-detail-field="agent">
          {main.agent === null ? (
            <span className="detail-quiet">not known</span>
          ) : (
            <AgentModelMark agent={main.agent} />
          )}
          <HarnessChip harness={harness} />
          <LivenessChip liveness={main.liveness} />
        </dd>
        {model.live && model.mainLine !== null ? (
          <>
            <dt>Live</dt>
            <dd data-detail-field="live">
              <span className="detail-main-line" data-main-line="">
                {mainLineText(model.mainLine, model.at)}
              </span>
            </dd>
          </>
        ) : null}
        {main.threads.length > 1 ? (
          <>
            <dt>Threads</dt>
            <dd data-detail-field="threads">{main.threads.length}, the node follows the latest</dd>
          </>
        ) : null}
        <dt>Documents</dt>
        <dd data-detail-field="documents">
          <Documents where={where} docs={main.documents} />
        </dd>
      </dl>
      <AgentThread link={main.t3} name="main" readOnly={false} launcher="main" />
      {main.agents.length === 0 ? null : (
        <>
          <h3 className="detail-section">Orchs</h3>
          <ul className="detail-agents" data-detail-agents="" aria-label="Orchs">
            {main.agents.map((a) => (
              <AgentEntry key={a.name} agent={a} />
            ))}
          </ul>
        </>
      )}
      {main.broken === null ? null : <p className="detail-error">{main.broken.error}</p>}
      <DrillFields row={main.drill} title="Drill" chip={main.broken === null} now={now} />
    </>
  );
}

function PrBody({ where, node }: { readonly where: Where; readonly node: PrNode }) {
  const pr = node.ghost ? null : node.pr;
  return (
    <>
      <dl className="detail-fields">
        <dt>State</dt>
        <dd data-detail-field="state">
          <StateChips node={node} />
        </dd>
        {pr === null ? null : (
          <>
            <dt>PR</dt>
            <dd data-detail-field="pr">
              <a
                className="detail-doc"
                href={pr.url}
                target="_blank"
                rel="noopener noreferrer"
                referrerPolicy="no-referrer"
                data-pr-link=""
              >
                {pr.url}
                <Icon name="arrow-up-right" />
              </a>
            </dd>
            {pr.merged === null ? null : (
              <>
                <dt>Merged</dt>
                <dd data-detail-field="merged">{timeText(pr.merged)}</dd>
              </>
            )}
          </>
        )}
        <dt>Documents</dt>
        <dd data-detail-field="documents">
          <Documents where={where} docs={node.documents} />
        </dd>
      </dl>
      {pr === null ? null : (
        <p className="detail-check">
          <PrCheckFailed reason={pr.checkFailed} />
        </p>
      )}
    </>
  );
}

function OtherBody({ where, node }: { readonly where: Where; readonly node: ModelNode }) {
  return (
    <dl className="detail-fields">
      <dt>State</dt>
      <dd data-detail-field="state">
        <StateChips node={node} />
      </dd>
      <dt>Documents</dt>
      <dd data-detail-field="documents">
        <Documents where={where} docs={node.documents} />
      </dd>
    </dl>
  );
}

/** The detail's heading. */
function heading(model: EffortModel, node: ModelNode): string {
  switch (node.type) {
    case "ticket":
      return labelled(node.label, node.title);
    case "main":
      return `Main${JOIN}${effortName(model)}`;
    case "placeholder":
      return PLACEHOLDER_WORDS[node.id].heading;
    case "spec":
      return "Spec";
    case "pr":
      return "Pull request";
  }
}

export function NodeDetail({
  environment,
  effort,
  model,
  node,
  onSelect,
  onClose,
}: NodeDetailProps) {
  const where = { environment, effort };
  const now = model.at;
  return (
    <aside className="node-detail" aria-label="Node detail" data-node-detail={nodeId(node)}>
      <header className="detail-head">
        <h2 data-detail-title="">{heading(model, node)}</h2>
        <Button
          size="sm"
          variant="ghost"
          aria-label="Close node detail"
          onClick={onClose}
          data-detail-close=""
        >
          <Icon name="x" />
        </Button>
      </header>
      {node.type === "ticket" ? (
        <TicketBody where={where} model={model} t={node} now={now} onSelect={onSelect} />
      ) : node.type === "main" ? (
        <MainBody where={where} model={model} main={node} now={now} />
      ) : node.type === "pr" ? (
        <PrBody where={where} node={node} />
      ) : (
        <OtherBody where={where} node={node} />
      )}
      {model.live ? null : (
        <p className="detail-note">
          You are looking at a past moment. Documents open at their current version, and a room
          shows its Cards as they are now.
        </p>
      )}
    </aside>
  );
}
