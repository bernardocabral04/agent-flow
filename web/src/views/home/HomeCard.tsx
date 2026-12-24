// An effort's card on home (ADR 0028, 0031, 0044; spec "Home"): an eyebrow
// line, its Project's 16 px mark (aria-hidden: the name is beside it) and the
// Project's name in muted text; then its title heading, opening its effort
// (main's `open` title, the Project being above it; its effort name when it
// has none), its state dot and word and its phase; its Environment chip, and
// "offline since …" while its Environment is Offline (VW-4: the last state
// this device saw); its Effort preview; its ETA (or its merge, once Finished)
// and main's NEXT; then its own items that need Bernardo, longest waiting
// first as the compiler serves them, each with its age and opening where he
// acts on it. Ages are read on the serving daemon's clock (`Home.now`), as
// the Sidebar reads them, so both say the same; while its Environment is
// Offline that is the clock of the last state this device saw, so an age
// reads as it was then (VW-4), beside "offline since …".
//
// A broken effort (ADR 0002) gets its own card: its id, opening its page,
// the broken chip and its error.

import type { AttentionItem } from "../../generated/AttentionItem";
import type { AttentionSubject } from "../../generated/AttentionSubject";
import type { BrokenEffort } from "../../generated/BrokenEffort";
import type { EffortCard } from "../../generated/EffortCard";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { EpochMs } from "../../generated/EpochMs";
import { NO_ETA_YET, PHASE_WORDS, STATE_MERGED } from "../../generated/words";
import { MdView } from "../../markdown/MdView";
import { pathOf } from "../../router";
import { itemPath, itemText } from "../../shell/attentionItems";
import { effortName, projectName } from "../../shell/efforts";
import type { OfflineMark } from "../../shell/homes";
import { ShellLink } from "../../shell/ShellLink";
import { BrokenChip } from "../../ui/BrokenChip";
import { Dot } from "../../ui/Dot";
import { EffortPhaseChip } from "../../ui/EffortPhaseChip";
import { EnvironmentChip } from "../../ui/EnvironmentChip";
import { Icon, type IconName } from "../../ui/Icon";
import { OfflineChip } from "../../ui/OfflineChip";
import { ProjectMark } from "../../ui/ProjectMark";
import { ageText, timeText } from "../../ui/time";
import { Preview } from "./Preview";

/** The icon beside an item, by what it is (decorative: its text says what it is). */
const ITEM_ICONS: Readonly<Record<AttentionSubject["kind"], IconName>> = {
  room: "message-square",
  ask: "hand",
  prompt: "triangle-alert",
  down: "circle-alert",
  late: "clock",
};

export interface HomeCardProps {
  readonly environment: EnvironmentId;
  readonly card: EffortCard;
  /** The serving daemon's clock when it served this card. */
  readonly now: EpochMs;
  /** Its Environment's Offline mark; `null` while it is not Offline. */
  readonly offline: OfflineMark | null;
}

export function HomeCard({ environment, card, now, offline }: HomeCardProps) {
  const name = effortName(card);
  const project = projectName(card);
  const title = card.subtitle === null || card.subtitle === "" ? name : card.subtitle;
  const word = card.finished !== null ? STATE_MERGED : PHASE_WORDS[card.dot];
  return (
    <article
      className="home-card"
      aria-label={name}
      data-home-effort={`${environment}/${card.effort}`}
      data-environment={environment}
      data-offline-effort={offline === null ? undefined : ""}
    >
      <p className="home-card-eyebrow" data-home-eyebrow="">
        <ProjectMark project={card.project} environment={environment} />
        <span className="home-card-project" data-home-project="">
          {project}
        </span>
      </p>
      <div className="home-card-head">
        <Dot state={card.dot} />
        <h3 className="home-card-title">
          <ShellLink
            className="home-card-link"
            to={pathOf({ view: "effort", environment, effort: card.effort })}
            title={name}
            data-home-open=""
          >
            {title}
          </ShellLink>
        </h3>
        <span className="home-card-state" data-home-state={card.dot}>
          {word}
        </span>
        <EffortPhaseChip phase={card.phase} />
      </div>
      <div className="home-card-chips">
        <EnvironmentChip environment={environment} />
        <OfflineMarkChip mark={offline} />
      </div>
      <Preview preview={card.preview} name={name} />
      <dl className="home-card-facts">
        <div className="home-card-fact">
          <dt>ETA</dt>
          <dd data-home-eta="" title={card.eta?.text}>
            <EtaText card={card} now={now} />
          </dd>
        </div>
        <div className="home-card-fact">
          <dt>NEXT</dt>
          <dd data-home-next="">
            {card.next === null ? (
              <span className="faint">No NEXT yet</span>
            ) : (
              <MdView
                tree={card.next.md}
                environment={environment}
                effort={card.effort}
                inline
                links={false}
              />
            )}
          </dd>
        </div>
      </dl>
      {card.waiting.length === 0 ? null : (
        <ul className="home-card-items" aria-label={`${name}: waiting on you`}>
          {card.waiting.map((item) => (
            <WaitingItem key={item.id} environment={environment} item={item} now={now} />
          ))}
        </ul>
      )}
    </article>
  );
}

/** The ETA's text, or the merge once Finished. */
function EtaText({ card, now }: { card: EffortCard; now: EpochMs }) {
  if (card.finished !== null) {
    return (
      <span className="home-card-merged" data-home-merged="">
        <Icon name="git-merge" />
        {STATE_MERGED} {timeText(card.finished.at, now)}
      </span>
    );
  }
  return card.eta === null ? <span className="faint">{NO_ETA_YET}</span> : card.eta.text;
}

/** One item that needs Bernardo, with its age; it opens where he acts on it. */
function WaitingItem({
  environment,
  item,
  now,
}: {
  environment: EnvironmentId;
  item: AttentionItem;
  now: EpochMs;
}) {
  return (
    <li>
      <ShellLink
        className="home-item"
        to={itemPath({ environment, item })}
        data-home-item={`${environment}/${item.id}`}
      >
        <Icon name={ITEM_ICONS[item.subject.kind]} />
        <span className="home-item-text">{itemText(item)}</span>
        <span className="home-item-age" data-age="">
          {ageText(now - item.since)}
        </span>
      </ShellLink>
    </li>
  );
}

/** An Environment's Offline chip, while it is Offline. */
function OfflineMarkChip({ mark }: { mark: OfflineMark | null }) {
  return mark === null ? null : <OfflineChip since={mark.since} needsRelease={mark.needsRelease} />;
}

/** A broken effort's card: never dropped, its error in words. */
export function BrokenCard({
  environment,
  broken,
  offline,
}: {
  environment: EnvironmentId;
  broken: BrokenEffort;
  offline: OfflineMark | null;
}) {
  return (
    <article
      className="home-card home-broken"
      aria-label={broken.effort}
      data-home-broken={`${environment}/${broken.effort}`}
    >
      <div className="home-card-head">
        <h3 className="home-card-title">
          <ShellLink
            className="home-card-link"
            to={pathOf({ view: "effort", environment, effort: broken.effort })}
            data-home-open=""
          >
            {broken.effort}
          </ShellLink>
        </h3>
        <BrokenChip error={broken.error} />
      </div>
      <div className="home-card-chips">
        <EnvironmentChip environment={environment} />
        <OfflineMarkChip mark={offline} />
      </div>
      <p className="home-broken-error" data-home-broken-error="">
        {broken.error}
      </p>
    </article>
  );
}
