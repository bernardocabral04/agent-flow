// The effort page's Banners (ADR 0007, 0020, 0028; spec "The effort page";
// BAN-3 to BAN-6, BAN-10, BAN-11), stacked under the top bar in the order the
// model serves them: Main down, Drill late, Harness unverified, missing
// capabilities, merged, then history under the Scrubber. The daemon decides
// which show and in what order (BAN-2); the page only draws them and runs
// their actions.
//
// - Each kind is its own `<Kind>Banner`; `BannerView`'s switch only picks it
//   and passes the variant's fields, `model` and `phone` (BAN-10).
// - The root is `<section className="banner banner-<kind>" data-banner=<kind>
//   aria-label=<Title>>`, its text a `<p className="banner-text">` opening with
//   the title span, its glyph an `<Icon>` at the start of it, then ` · `
//   (BAN-3, BAN-4, BAN-11). The title is `BANNER_TITLES`'s (BAN-12).
// - On the phone each Banner has its compact text (`useIsPhone`), and every
//   control is at least 44 px: `Button size="sm"` takes `--target-min` (BAN-5).
// - Its actions (story 64; ADR 0044): Main down offers Abandon (`abandon`),
//   merged offers Settle (`settle`); once the effort is on the Settled shelf
//   each says so instead. A settled or abandoned effort's page offers
//   Un-settle (`unsettle`) on its settled line, under the Banners: it is a
//   fact of the effort, not a Banner kind (BAN-1). Each runs through
//   `useAction` (VW-3) on a `Button size="sm"`, disabled while it runs, after
//   it ran until the model stops offering it, and while the Environment is
//   not online (VW-4); a refusal shows its line in
//   `<p className="banner-error" role="alert">` (BAN-6). Actions are about
//   now: a replayed moment offers none.
// - Writes are not adapted (GEN-3): on an Environment whose daemon lacks the
//   route (`protocol.ts`'s `lacks`: Settle and Un-settle on protocol 1), the
//   action is disabled with its reason.
// - The missing-capability Banner is neutral and folds to its one line, per
//   device, in the browser store (`store/folds.ts`, carry-forward 24).
//
// Ported from matt-board's `web/src/views/effort/Banners.tsx`. Not ported:
// the resume command and Copy (main is a T3 thread, ADR 0030; "Open in T3"
// takes their place).

import "./effort.css";
import { type ReactNode, useEffect, useState } from "react";
import { useConnection } from "../../api/client";
import { lacks } from "../../api/protocol";
import { useAction } from "../../api/useAction";
import type { AlarmRule } from "../../generated/AlarmRule";
import type { Banner } from "../../generated/Banner";
import type { BannerKind } from "../../generated/BannerKind";
import type { EffortId } from "../../generated/EffortId";
import type { EffortModel } from "../../generated/EffortModel";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { EpochMs } from "../../generated/EpochMs";
import type { Harness } from "../../generated/Harness";
import type { MainDownReason } from "../../generated/MainDownReason";
import type { MissingCapability } from "../../generated/MissingCapability";
import {
  ABANDONED,
  ALARM_RULE_WORDS,
  BANNER_TITLES,
  DRILL_LATE_ACTION,
  HARNESS_WORDS,
  JOIN,
  LABEL_JOIN,
  MAIN_DOWN_REASON_WORDS,
  PUSH_NOT_SENT,
  SETTLED_SHELF,
  SPACE,
  STATE_MERGED,
} from "../../generated/words";
import { isFolded, setFolded } from "../../store/folds";
import { Button, type ButtonVariant } from "../../ui/Button";
import { Icon, type IconName } from "../../ui/Icon";
import { OpenInT3 } from "../../ui/OpenInT3";
import { timeText } from "../../ui/time";
import { useIsPhone } from "../../ui/useIsPhone";

export interface BannersProps {
  /** The model shown: its `banners`, already in stacking order. */
  readonly model: EffortModel;
}

/** The Banners, then the settled line; nothing when there is neither. */
export function Banners({ model }: BannersProps) {
  const phone = useIsPhone();
  return (
    <div className="banners" data-banners="">
      {model.banners.map((banner) => (
        <BannerView key={bannerKey(banner)} banner={banner} model={model} phone={phone} />
      ))}
      <SettledLine model={model} phone={phone} />
    </div>
  );
}

/** A Banner's key: its kind, and a missing-capability Banner's harness (one per Harness). */
function bannerKey(banner: Banner): string {
  return banner.kind === "missing-capabilities" ? `${banner.kind}-${banner.harness}` : banner.kind;
}

/** Picks the kind's Banner and passes it the variant's fields, the model and the phone. */
function BannerView({
  banner,
  model,
  phone,
}: {
  banner: Banner;
  model: EffortModel;
  phone: boolean;
}) {
  switch (banner.kind) {
    case "main-down":
      return (
        <MainDownBanner
          since={banner.since}
          reason={banner.reason}
          t3={banner.t3}
          pushNotSent={banner.pushNotSent}
          abandonOffered={banner.abandonOffered}
          model={model}
          phone={phone}
        />
      );
    case "drill-late":
      return (
        <DrillLateBanner
          rule={banner.rule}
          since={banner.since}
          reason={banner.reason}
          t3={banner.t3}
          pushNotSent={banner.pushNotSent}
          model={model}
          phone={phone}
        />
      );
    case "harness-unverified":
      return (
        <HarnessUnverifiedBanner
          harness={banner.harness}
          running={banner.running}
          verified={banner.verified}
          model={model}
          phone={phone}
        />
      );
    case "missing-capabilities":
      return (
        <MissingCapabilitiesBanner
          harness={banner.harness}
          capabilities={banner.capabilities}
          model={model}
          phone={phone}
        />
      );
    case "merged":
      return (
        <MergedBanner
          at={banner.at}
          url={banner.url}
          settleOffered={banner.settleOffered}
          model={model}
          phone={phone}
        />
      );
    case "history":
      return <HistoryBanner at={banner.at} model={model} phone={phone} />;
  }
}

/** Each kind's glyph, at the start of its title (BAN-4). */
const BANNER_ICONS: Readonly<Record<BannerKind, IconName>> = {
  "main-down": "circle-alert",
  "drill-late": "clock",
  "harness-unverified": "triangle-alert",
  "missing-capabilities": "info",
  merged: "git-merge",
  history: "history",
};

/**
 * A Banner's frame: its kind's class and hook, named by its title, and its
 * text, which opens with the glyph, the title and ` · ` (BAN-3, BAN-11).
 * The rest of the Banner follows the text.
 */
function BannerFrame({
  kind,
  text,
  children,
  data,
}: {
  kind: BannerKind;
  text: ReactNode;
  children?: ReactNode;
  data?: Readonly<Record<`data-${string}`, string>>;
}) {
  const title = BANNER_TITLES[kind];
  return (
    <section className={`banner banner-${kind}`} data-banner={kind} aria-label={title} {...data}>
      <p className="banner-text" data-banner-text="">
        <span className="banner-title" data-banner-title="">
          <Icon name={BANNER_ICONS[kind]} className="banner-icon" />
          {title}
        </span>
        {JOIN}
        {text}
      </p>
      {children}
    </section>
  );
}

/** A phrase as a sentence's start: its first letter upper-case. */
function capitalised(text: string): string {
  return `${text.charAt(0).toUpperCase()}${text.slice(1)}`;
}

/** "Open in T3" on main's thread, never a Send. */
function MainThread({ link }: { link: string | null }) {
  return <OpenInT3 link={link} thread="main's thread" className="banner-link" data-banner-t3="" />;
}

/** `push not sent: <why>` under an alarm's Banner whose push did not go (PSH-6). */
function PushNotSent({ why }: { why: string | null }) {
  if (why === null) return null;
  return (
    <p className="banner-note banner-push" data-banner-push="">
      {PUSH_NOT_SENT}
      {LABEL_JOIN}
      {why}
    </p>
  );
}

/** Settled or abandoned: either way the effort sits on the Settled shelf. */
function onShelf(model: EffortModel): boolean {
  return model.flags.settled !== null || model.flags.abandoned !== null;
}

/** Where a settled or abandoned effort sits, in words. */
const ON_THE_SHELF = `On the ${SETTLED_SHELF} shelf`;

/** `On the Settled shelf`, or `Abandoned · on the Settled shelf`. */
function shelfText(abandoned: boolean): string {
  return abandoned ? `${capitalised(ABANDONED)}${JOIN}on the ${SETTLED_SHELF} shelf` : ON_THE_SHELF;
}

/** What a Banner says in place of its action once the effort is on the Settled shelf. */
function SettledNote({ model }: { model: EffortModel }) {
  return (
    <span className="banner-note" data-banner-settled="">
      <Icon name="archive" />
      {shelfText(model.flags.abandoned !== null)}
    </span>
  );
}

/** The write routes a Banner's action sends. */
type BannerRoute = "abandon" | "settle" | "unsettle";

/** Why Settle and Un-settle are disabled on an Environment behind the page (`lacks`). */
const SETTLE_BEHIND = "behind: Settle after its Release";

/**
 * One Banner action (BAN-6): `route` on the effort, through the
 * Environment's client. Disabled while the model does not offer it, while it
 * runs, after it ran until the model's offer changes (a second click is never
 * sent), and while the Environment is not online; a refusal, or no answer,
 * shows its line. Its callers key it on the offer, so a change in what is
 * offered starts it afresh.
 */
function BannerAction({
  environment,
  effort,
  route,
  offered,
  variant = "default",
  icon,
  title,
  children,
}: {
  environment: EnvironmentId;
  effort: EffortId;
  route: BannerRoute;
  offered: boolean;
  variant?: ButtonVariant;
  icon: IconName;
  title: string;
  children: ReactNode;
}) {
  const action = useAction(environment, route);
  const connection = useConnection(environment);
  const behind = connection?.kind === "online" && lacks(route, connection.hello.protocol);
  const [sent, setSent] = useState(false);
  const send = (): void => {
    void action.send({ params: { effort }, body: {} }).then((answer) => {
      if (answer !== undefined) setSent(true);
    });
  };
  const error =
    action.refusal?.error ??
    (action.unreachable ? "The Environment did not answer: try again once it is back." : null);
  return (
    <>
      <Button
        size="sm"
        variant={variant}
        onClick={send}
        disabled={!offered || behind || action.disabled || action.pending || sent}
        aria-busy={action.pending}
        title={behind ? SETTLE_BEHIND : title}
        data-banner-action={route}
      >
        <Icon name={icon} />
        {children}
      </Button>
      {behind ? (
        <p className="banner-note" data-banner-behind={route}>
          {SETTLE_BEHIND}
        </p>
      ) : null}
      {error === null ? null : (
        <p className="banner-error" role="alert" data-banner-error={route}>
          {error}
        </p>
      )}
    </>
  );
}

function MainDownBanner({
  since,
  reason,
  t3,
  pushNotSent,
  abandonOffered,
  model,
  phone,
}: {
  since: EpochMs;
  reason: MainDownReason;
  t3: string | null;
  pushNotSent: string | null;
  abandonOffered: boolean;
  model: EffortModel;
  phone: boolean;
}) {
  const when = timeText(since, model.at);
  const why = MAIN_DOWN_REASON_WORDS[reason];
  const environment = model.environment;
  const settled = onShelf(model);
  const abandonable = !settled && environment !== null && model.live;
  return (
    <BannerFrame
      kind="main-down"
      text={
        phone
          ? `${why}, since ${when}.`
          : `${why}, since ${when}. Main takes no turn until its thread runs again.${
              abandonable && abandonOffered
                ? " Abandon puts the effort on the Settled shelf; it comes back if a main registers for it again."
                : ""
            }`
      }
    >
      <PushNotSent why={pushNotSent} />
      <div className="banner-actions">
        <MainThread link={t3} />
        {settled ? (
          <SettledNote model={model} />
        ) : !abandonable || environment === null ? null : (
          <BannerAction
            key={String(abandonOffered)}
            environment={environment}
            effort={model.effort}
            route="abandon"
            offered={abandonOffered}
            variant="danger"
            icon="ban"
            title="Put it on the Settled shelf, marked abandoned. It comes back if a main registers for it again."
          >
            Abandon
          </BannerAction>
        )}
      </div>
    </BannerFrame>
  );
}

function DrillLateBanner({
  rule,
  since,
  reason,
  t3,
  pushNotSent,
  model,
  phone,
}: {
  rule: AlarmRule;
  since: EpochMs;
  reason: string;
  t3: string | null;
  pushNotSent: string | null;
  model: EffortModel;
  phone: boolean;
}) {
  const fired = `${ALARM_RULE_WORDS[rule]}, since ${timeText(since, model.at)}`;
  return (
    <BannerFrame
      kind="drill-late"
      text={phone ? `${fired}.` : `${fired}: ${reason}. ${capitalised(DRILL_LATE_ACTION)}.`}
    >
      <PushNotSent why={pushNotSent} />
      <div className="banner-actions">
        <MainThread link={t3} />
      </div>
    </BannerFrame>
  );
}

function HarnessUnverifiedBanner({
  harness,
  running,
  verified,
  phone,
}: {
  harness: Harness;
  running: string;
  verified: string | null;
  model: EffortModel;
  phone: boolean;
}) {
  const name = HARNESS_WORDS[harness];
  return (
    <BannerFrame
      kind="harness-unverified"
      text={
        phone
          ? `${name} ${running}, not verified. Nothing is blocked.`
          : `main runs ${name} ${running}, which no Harness verification passed on (${
              verified === null ? "never verified" : `last passed on ${verified}`
            }). Nothing is blocked; run agent-flow harness verify to verify it.`
      }
    />
  );
}

/** `2 optional capabilities`, or `1 optional capability`. */
function capabilitiesText(n: number): string {
  return n === 1 ? "1 optional capability" : `${n} optional capabilities`;
}

function MissingCapabilitiesBanner({
  harness,
  capabilities,
  model,
  phone,
}: {
  harness: Harness;
  capabilities: MissingCapability[];
  model: EffortModel;
  phone: boolean;
}) {
  const environment = model.environment;
  const [folded, setFoldedHere] = useState(false);
  // Once Bernardo toggles it here, the stored fold read late never overrides him.
  const [toggled, setToggled] = useState(false);
  useEffect(() => {
    if (environment === null || toggled) return;
    let current = true;
    isFolded(environment, model.effort, "missing-capabilities").then(
      (was) => {
        if (current) setFoldedHere(was);
      },
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [environment, model.effort, toggled]);
  const toggle = (): void => {
    const next = !folded;
    setToggled(true);
    setFoldedHere(next);
    if (environment !== null) {
      // Kept on this device; a store that refuses leaves it unfolded next time.
      setFolded(environment, model.effort, "missing-capabilities", next).catch(() => undefined);
    }
  };
  const count = capabilitiesText(capabilities.length);
  const list = `missing-capabilities-${harness}`;
  return (
    <BannerFrame
      kind="missing-capabilities"
      data={{ "data-harness": harness, "data-folded": folded ? "true" : "false" }}
      text={
        phone
          ? `${HARNESS_WORDS[harness]}, ${count} missing.`
          : `${HARNESS_WORDS[harness]} runs without ${count}. Everything else works; here is what is lost.`
      }
    >
      <div className="banner-actions">
        <Button
          size="sm"
          variant="ghost"
          onClick={toggle}
          aria-expanded={!folded}
          aria-controls={list}
          data-banner-fold=""
        >
          <Icon name={folded ? "chevron-right" : "chevron-down"} />
          {folded ? "Show" : "Fold"}
        </Button>
      </div>
      {folded ? null : (
        <ul className="banner-list" id={list}>
          {capabilities.map((c) => (
            <li key={c.id} data-capability={c.id}>
              <span className="banner-capability">{c.capability}</span>
              {LABEL_JOIN}
              {c.lost}
            </li>
          ))}
        </ul>
      )}
    </BannerFrame>
  );
}

/** `PR #42` for a pull-request URL, else the URL. */
function prText(url: string): string {
  const n = /\/pull\/(\d+)\/?$/.exec(url)?.[1];
  return n === undefined ? `PR ${url}` : `PR #${n}`;
}

function MergedBanner({
  at,
  url,
  settleOffered,
  model,
  phone,
}: {
  at: EpochMs;
  url: string;
  settleOffered: boolean;
  model: EffortModel;
  phone: boolean;
}) {
  const when = timeText(at, model.at);
  const settled = onShelf(model);
  const environment = model.environment;
  const pr = (
    <a className="banner-link" href={url} target="_blank" rel="noreferrer" data-banner-pr="">
      {prText(url)}
    </a>
  );
  const rest = settled
    ? "."
    : settleOffered
      ? ". Nothing here requires attention: settle it?"
      : ". It can be settled once nothing here requires attention.";
  return (
    <BannerFrame
      kind="merged"
      text={
        phone ? (
          <>
            {pr}, {when}
          </>
        ) : (
          <>
            {pr}
            {SPACE}
            {STATE_MERGED}
            {SPACE}
            {when}
            {rest}
          </>
        )
      }
    >
      <div className="banner-actions">
        {settled ? (
          <SettledNote model={model} />
        ) : environment === null || !model.live ? null : (
          <BannerAction
            key={String(settleOffered)}
            environment={environment}
            effort={model.effort}
            route="settle"
            offered={settleOffered}
            icon="archive"
            title={
              settleOffered
                ? "Put it on the Settled shelf. Un-settle brings it back."
                : "Settle is offered once nothing here requires attention."
            }
          >
            Settle
          </BannerAction>
        )}
      </div>
    </BannerFrame>
  );
}

/** A write's time to the second: `14:02:05`, or `11 Dec 14:02:05`. */
export function momentText(at: EpochMs, now: EpochMs): string {
  return `${timeText(at, now)}:${String(new Date(at).getSeconds()).padStart(2, "0")}`;
}

function HistoryBanner({ at, phone }: { at: EpochMs; model: EffortModel; phone: boolean }) {
  const when = momentText(at, Date.now());
  return (
    <BannerFrame
      kind="history"
      text={
        phone
          ? `replaying ${when}.`
          : `replaying ${when}. The graph shows that moment, with its drill records; ETA, NEXT and main's live line are live only, and Documents and rooms open as they are now.`
      }
    />
  );
}

/**
 * A settled or abandoned effort's line, under the Banners, with Un-settle
 * (`unsettle`). A Legacy effort is on the Settled shelf for good, and a
 * replayed moment offers no action: neither shows it.
 */
function SettledLine({ model, phone }: { model: EffortModel; phone: boolean }) {
  const { settled, abandoned, legacy } = model.flags;
  const environment = model.environment;
  if (legacy || !model.live || environment === null) return null;
  if (settled === null && abandoned === null) return null;
  const since = abandoned?.at ?? settled?.at ?? null;
  const what = shelfText(abandoned !== null);
  return (
    <section
      className="effort-settled"
      aria-label={ON_THE_SHELF}
      data-effort-settled={abandoned === null ? "settled" : "abandoned"}
    >
      <p className="banner-text" data-banner-text="">
        <Icon name="archive" className="banner-icon" />
        {since === null || phone ? what : `${what} since ${timeText(since, model.at)}`}
      </p>
      <div className="banner-actions">
        <BannerAction
          environment={environment}
          effort={model.effort}
          route="unsettle"
          offered
          icon="undo-2"
          title="Bring it back from the Settled shelf."
        >
          Un-settle
        </BannerAction>
      </div>
    </section>
  );
}
