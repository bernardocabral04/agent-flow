// An Environment's state beside its name (`environmentState.ts`), and its
// Agent Flow version as it last said. Live and connecting are a dot and a
// word ("behind" beside a live one); offline is the shared OfflineChip
// ("offline since …", "offline: needs a Release"); pair again, not an Allowed
// device and a clock fault are the EnvironmentStateChip. Each carries
// `data-environment-state`.

import { Chip } from "../../ui/Chip";
import { Dot } from "../../ui/Dot";
import { EnvironmentBehindChip } from "../../ui/EnvironmentBehindChip";
import { EnvironmentStateChip } from "../../ui/EnvironmentStateChip";
import { OfflineChip } from "../../ui/OfflineChip";
import { type EnvironmentState, STATE_WORDS } from "./environmentState";

export function EnvironmentStatus({
  state,
  version,
}: {
  state: EnvironmentState;
  version: string;
}) {
  return (
    <>
      <StateMark state={state} />
      <Chip tone="sha" title="its Agent Flow Release, as it last said" data-environment-version="">
        {version}
      </Chip>
    </>
  );
}

function StateMark({ state }: { state: EnvironmentState }) {
  switch (state.kind) {
    case "offline":
    case "needs-release":
      return (
        <span className="env-status" data-environment-state={state.kind}>
          <OfflineChip since={state.since} needsRelease={state.kind === "needs-release"} />
        </span>
      );
    case "live":
    case "connecting":
      return (
        <span className="env-status" data-environment-state={state.kind}>
          <Dot state={state.kind === "live" ? "ready-to-start" : null} />
          <span className="env-word" title={STATE_WORDS[state.kind].meaning}>
            {STATE_WORDS[state.kind].word}
          </span>
          {state.kind === "live" && state.behind ? <EnvironmentBehindChip /> : null}
        </span>
      );
    case "clock":
      return <EnvironmentStateChip state="clock" line={state.line} />;
    case "pair-again":
    case "forbidden":
      return <EnvironmentStateChip state={state.kind} />;
  }
}
