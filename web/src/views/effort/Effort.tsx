// The effort page at `/e/<environment>/<effort>` (VW-1; ADR 0007, 0028, 0034;
// spec "The effort page"; room 12's prototype), top to bottom:
//
//   1. the Banners, under the top bar (`Banners.tsx`), and a settled or
//      abandoned effort's line with Un-settle;
//   2. "Main asks you" (`asks/MainAsks.tsx`, ticket 74);
//   3. the effort's Environment chip (ADR 0031), the Status band
//      (`StatusBand.tsx`) and main's live line (`LiveLine.tsx`);
//   4. the swimlane graph and the node detail (`graph/EffortGraph.tsx`, ticket 73);
//   5. the Scrubber (`Scrubber.tsx`), on the Mac only.
//
// It reads the effort's model through `useModel` (VW-2): live, or replayed at
// the Scrubber's moment. The moment is in the URL (`?at=<epoch ms>`, absent
// for live), so a replayed moment is a link; the Scrubber moves it, replacing
// the history entry. While a new moment loads, the model before it stays on
// screen. The phone has no Scrubber and always shows live.
//
// While its Environment is offline (VW-4) the page renders the last state
// this device saw, from the browser store, with "offline since …" at its
// top; every send is disabled (`useAction`'s `disabled`), and no earlier
// moment can be fetched, so it shows that last live state. The mark holds
// through the client's retries, as home's does (`shell/homes.tsx`).
//
// Ported from matt-board's `web/src/views/effort/EffortPage.tsx`.

import "./effort.css";
import { useCallback, useEffect, useRef, useState } from "react";
import { useModel } from "../../api/useModel";
import type { EffortId } from "../../generated/EffortId";
import type { EffortModel } from "../../generated/EffortModel";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { EpochMs } from "../../generated/EpochMs";
import { EffortGraph } from "../../graph/EffortGraph";
import { pathOf, subscribeLocation } from "../../router";
import { type OfflineMark, offlineMark } from "../../shell/homes";
import { ShellLink } from "../../shell/ShellLink";
import { Button } from "../../ui/Button";
import { EnvironmentChip } from "../../ui/EnvironmentChip";
import { Icon } from "../../ui/Icon";
import { OfflineChip } from "../../ui/OfflineChip";
import { useIsPhone } from "../../ui/useIsPhone";
import { MainAsks } from "./asks/MainAsks";
import { Banners } from "./Banners";
import { LiveLine } from "./LiveLine";
import { Scrubber } from "./Scrubber";
import { StatusBand } from "./StatusBand";

export function Effort({ environment, effort }: { environment: EnvironmentId; effort: EffortId }) {
  // A new effort starts afresh: its own moment, its own last model.
  return <EffortPage key={`${environment}/${effort}`} environment={environment} effort={effort} />;
}

/** The URL's moment: `at` (`undefined` for live), and whether its `?at=` is not a time. */
interface Moment {
  at: EpochMs | undefined;
  bad: boolean;
}

/** The `?at=` moment of the location. */
function momentOfLocation(): Moment {
  const text = new URLSearchParams(location.search).get("at");
  if (text === null) return { at: undefined, bad: false };
  const at = /^\d+$/.test(text) ? Number(text) : Number.NaN;
  return Number.isSafeInteger(at) ? { at, bad: false } : { at: undefined, bad: true };
}

/** The moment in the URL; `seek` replaces the history entry with another. */
function useMoment(): [Moment, (at: EpochMs | undefined) => void] {
  const [moment, setMoment] = useState(momentOfLocation);
  // Back, forward and a link within the page (`navigate`) all move it.
  useEffect(() => subscribeLocation(() => setMoment(momentOfLocation())), []);
  const seek = useCallback((next: EpochMs | undefined) => {
    const search = new URLSearchParams(location.search);
    if (next === undefined) search.delete("at");
    else search.set("at", String(Math.round(next)));
    const query = search.toString();
    history.replaceState(
      history.state,
      "",
      `${location.pathname}${query === "" ? "" : `?${query}`}${location.hash}`,
    );
    setMoment({ at: next, bad: false });
  }, []);
  return [moment, seek];
}

/** The Environment's Offline mark, kept through a retry's `connecting`. */
function useOfflineMark(connection: Parameters<typeof offlineMark>[1]): OfflineMark | null {
  const mark = useRef<OfflineMark | null>(null);
  mark.current = offlineMark(mark.current, connection);
  return mark.current;
}

function EffortPage({ environment, effort }: { environment: EnvironmentId; effort: EffortId }) {
  const phone = useIsPhone();
  const [wanted, seek] = useMoment();
  const live = useModel(environment, { route: "effort", effort });
  const online = live.connection?.kind === "online";
  const offline = useOfflineMark(live.connection);
  // A moment is replayed only within the effort's range, as the live model
  // spans it: before its `open` nothing had happened, and after its end (now,
  // live) nothing has yet. Until the live model says, the page shows live.
  const range = live.data?.range;
  const within =
    wanted.at !== undefined &&
    range !== undefined &&
    wanted.at >= range.start &&
    wanted.at <= range.end;
  const outside = wanted.at !== undefined && range !== undefined && !within;
  // The phone always shows live; Offline, no earlier moment can be fetched
  // (while it only reconnects, the moment holds and loads once it answers).
  const at = phone || offline !== null || !within ? undefined : wanted.at;
  const moment = useModel(environment, { route: "effort", effort, at });
  const shown = at === undefined ? live : moment;

  // While a new moment loads, the model before it stays on screen; a moment
  // opened from a link shows live until it loads (or says it was refused).
  const previous = useRef<EffortModel | undefined>(undefined);
  if (shown.data !== undefined) previous.current = shown.data;
  const model = shown.data ?? previous.current ?? live.data;
  const pending = shown.data === undefined && shown.refusal === undefined;

  if (model === undefined) {
    return (
      <main
        className="effort"
        data-view="effort"
        data-environment={environment}
        data-effort={effort}
      >
        <OfflineLine mark={offline} />
        <NoModel
          environment={environment}
          effort={effort}
          state={
            live.refusal === undefined
              ? { kind: offline === null ? "loading" : "not-seen" }
              : live.refusal.code === "not-found"
                ? { kind: "not-found" }
                : { kind: "refused", line: live.refusal.error }
          }
          retry={live.refresh}
        />
      </main>
    );
  }

  return (
    <main
      className={phone ? "effort effort-phone" : "effort"}
      data-view="effort"
      data-environment={environment}
      data-effort={effort}
      data-live={model.live ? "true" : "false"}
      aria-busy={pending}
    >
      <OfflineLine mark={offline} />
      {wanted.bad && !phone ? (
        <p className="effort-notice-quiet" role="status" data-effort-notice="bad-moment">
          That replay moment is not a time; showing live.
        </p>
      ) : null}
      {outside && !phone ? (
        <p className="effort-notice-quiet" role="status" data-effort-notice="outside-moment">
          That replay moment is outside this effort's writes; showing live.
        </p>
      ) : null}
      {at !== undefined && moment.refusal !== undefined ? (
        <div className="effort-notice-quiet" role="alert" data-effort-notice="moment-refused">
          <Icon name="triangle-alert" />
          <span>That moment did not load: {moment.refusal.error}</span>
          <Button size="sm" onClick={() => seek(undefined)} data-effort-back-live="">
            Back to live
          </Button>
        </div>
      ) : null}
      <Banners model={model} />
      <MainAsks environment={environment} effort={effort} />
      <div className="effort-status" data-effort-status="">
        <div className="effort-chips">
          <EnvironmentChip environment={environment} />
        </div>
        <StatusBand environment={environment} model={model} online={online} offline={offline} />
        <LiveLine model={model} />
      </div>
      <div className="effort-graph" data-effort-graph="">
        <EffortGraph environment={environment} effort={effort} at={at} />
      </div>
      {phone ? null : (
        <Scrubber
          // The track is the live model's: a replayed moment's range ends at its last write.
          model={live.data ?? model}
          at={at}
          onSeek={seek}
          // A refused moment never loads: play does not step on from it.
          pending={shown.data === undefined}
          disabled={!online}
        />
      )}
    </main>
  );
}

/** "offline since …" at the top of the page, while the Environment is Offline (VW-4). */
function OfflineLine({ mark }: { mark: OfflineMark | null }) {
  if (mark === null) return null;
  return (
    <p className="effort-offline" role="status" data-effort-offline="">
      <OfflineChip since={mark.since} needsRelease={mark.needsRelease} />
      <span>The last state this device saw. Nothing is sent until it is back.</span>
    </p>
  );
}

/** Why there is no model to show. */
type NoModelState =
  | { kind: "loading" }
  /** Offline, and never seen on this device. */
  | { kind: "not-seen" }
  | { kind: "not-found" }
  | { kind: "refused"; line: string };

/** What the page says with no model to show. */
function NoModel({
  environment,
  effort,
  state,
  retry,
}: {
  environment: EnvironmentId;
  effort: EffortId;
  state: NoModelState;
  retry: () => Promise<void>;
}) {
  const [retrying, setRetrying] = useState(false);
  if (state.kind === "not-found") {
    return (
      <div className="effort-notice" role="alert" data-effort-notice="not-found">
        <Icon name="triangle-alert" />
        <span>
          There is no effort “{effort}” on {environment}.
        </span>
        <ShellLink
          className="btn btn-default btn-sm"
          to={pathOf({ view: "home" })}
          data-effort-home=""
        >
          Back to home
        </ShellLink>
      </div>
    );
  }
  if (state.kind === "refused") {
    const again = (): void => {
      setRetrying(true);
      void retry().finally(() => setRetrying(false));
    };
    return (
      <div className="effort-notice" role="alert" data-effort-notice="refused">
        <Icon name="triangle-alert" />
        <span>The effort did not load: {state.line}</span>
        <Button
          size="sm"
          onClick={again}
          disabled={retrying}
          aria-busy={retrying}
          data-effort-retry=""
        >
          <Icon name="refresh-cw" />
          Try again
        </Button>
      </div>
    );
  }
  if (state.kind === "not-seen") {
    return (
      <p className="effort-notice" role="status" data-effort-notice="not-seen">
        This device has not seen this effort yet. It shows once its Environment is back.
      </p>
    );
  }
  return (
    <p className="effort-notice" role="status" data-effort-notice="loading">
      Loading…
    </p>
  );
}
