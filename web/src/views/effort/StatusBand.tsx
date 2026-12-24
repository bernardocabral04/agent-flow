// The Status band (ADR 0007, 0028; spec "The effort page"): three cells above
// the graph, side by side on the Mac and stacked on the phone.
//
// - Requires attention: the model's one set (`model.attention`, at the
//   moment shown, longest waiting first), its count, and each item with
//   its age, opening where Bernardo acts on it (a room in its room, an ask on
//   this page, a prompt or an alarm on this page's Banner or node), as home
//   and the room strip open it (`shell/attentionItems.ts`).
// - ETA: `model.eta.text`, exactly as `agent-flow eta` prints it; a Finished
//   effort shows its merge instead.
// - NEXT: main's NEXT, rendered once through `<MdView inline>`.
// ETA and NEXT are forecasts about now (ADR 0007): while the page replays an
// earlier moment (`model.live` false) both cells say they are live only.
// Ages are read on the serving daemon's clock (`model.at`), as home reads
// them.
//
// Ported from matt-board's `web/src/views/effort/StatusBand.tsx`; main's live
// line moved to its own line under the band (`LiveLine.tsx`).

import "./effort.css";
import type { AttentionItem } from "../../generated/AttentionItem";
import type { AttentionSubject } from "../../generated/AttentionSubject";
import type { EffortModel } from "../../generated/EffortModel";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import { NO_ETA_YET, SPACE, STATE_MERGED } from "../../generated/words";
import { MdView } from "../../markdown/MdView";
import { itemPath, itemText } from "../../shell/attentionItems";
import type { OfflineMark } from "../../shell/homes";
import { ShellLink } from "../../shell/ShellLink";
import { Count } from "../../ui/Count";
import { Icon, type IconName } from "../../ui/Icon";
import { ageText, timeText } from "../../ui/time";

export interface StatusBandProps {
  /** The Environment it came from. */
  readonly environment: EnvironmentId;
  /** The model shown, live or replayed. */
  readonly model: EffortModel;
  /** The Environment is online. The band no longer reads it: every item opens the same way. */
  readonly online: boolean;
  /** Its Offline mark, while it is Offline. The band no longer reads it. */
  readonly offline: OfflineMark | null;
}

export function StatusBand({ environment, model }: StatusBandProps) {
  return (
    <section className="status-band" aria-label="Status band" data-status-band="">
      <AttentionCell environment={environment} model={model} />
      <section className="status-cell" aria-labelledby="status-eta-h" data-status-cell="eta">
        <h2 className="status-head" id="status-eta-h">
          ETA
        </h2>
        <p className="status-value" data-status-eta="">
          <EtaValue model={model} />
        </p>
      </section>
      <section className="status-cell" aria-labelledby="status-next-h" data-status-cell="next">
        <h2 className="status-head" id="status-next-h">
          Next
        </h2>
        <p className="status-value" data-status-next="">
          <NextValue environment={environment} model={model} />
        </p>
      </section>
    </section>
  );
}

/** A cell's "live only", while the page replays an earlier moment. */
function LiveOnly() {
  return (
    <span className="status-quiet" data-live-only="">
      live only
    </span>
  );
}

function EtaValue({ model }: { model: EffortModel }) {
  if (!model.live) return <LiveOnly />;
  const finished = model.flags.finished;
  if (finished !== null) {
    return (
      <span className="status-merged" data-status-merged="">
        <Icon name="git-merge" />
        {STATE_MERGED}
        {SPACE}
        {timeText(finished.at, model.at)}
      </span>
    );
  }
  if (model.eta === null) return <span className="status-quiet">{NO_ETA_YET}</span>;
  return <span>{model.eta.text}</span>;
}

function NextValue({ environment, model }: { environment: EnvironmentId; model: EffortModel }) {
  if (!model.live) return <LiveOnly />;
  const next = model.next?.find((line) => line.writer === "main") ?? null;
  if (next === null) return <span className="status-quiet">No NEXT yet</span>;
  return <MdView tree={next.md} environment={environment} effort={model.effort} inline />;
}

/** The icon beside an item, by what it is (decorative: its text says what it is). */
const ITEM_ICONS: Readonly<Record<AttentionSubject["kind"], IconName>> = {
  room: "message-square",
  ask: "hand",
  prompt: "triangle-alert",
  down: "circle-alert",
  late: "clock",
};

function AttentionCell({ environment, model }: Pick<StatusBandProps, "environment" | "model">) {
  const items = model.attention;
  const none =
    model.flags.finished !== null
      ? "Nothing: the effort has finished."
      : model.live
        ? "Nothing: the effort moves on its own."
        : "Nothing at this moment.";
  return (
    <section
      className="status-cell status-cell-attention"
      aria-labelledby="status-attention-h"
      data-status-cell="attention"
    >
      <h2 className="status-head" id="status-attention-h">
        Requires attention <Count n={items.length} />
      </h2>
      {items.length === 0 ? (
        <p className="status-value status-quiet">{none}</p>
      ) : (
        <ul className="attention-list">
          {items.map((item) => (
            <AttentionRow key={item.id} environment={environment} item={item} now={model.at} />
          ))}
        </ul>
      )}
    </section>
  );
}

function AttentionRow({
  environment,
  item,
  now,
}: {
  environment: EnvironmentId;
  item: AttentionItem;
  now: number;
}) {
  return (
    <li>
      <ShellLink
        className="attention-item"
        to={itemPath({ environment, item })}
        data-attention={item.id}
      >
        <Icon name={ITEM_ICONS[item.subject.kind]} />
        <span className="attention-what">{itemText(item)}</span>
        <span className="attention-age" data-age="">
          {ageText(now - item.since)}
        </span>
      </ShellLink>
    </li>
  );
}
