// The Sidebar's Environments (ADR 0031, 0034, 0042, 0050; spec "The shell",
// "The Environments section"): every Environment this device paired with, in
// the catalog's order.
//
// - Folded, each is one line: its toggle's chevron, its Machine kind's icon
//   (`EnvironmentIcon`, decorative beside the name), its name, and its state
//   as a dot alone (`DOT_LOOK`), whose words (`stateWords`) are its
//   accessible name and tooltip. No version.
// - Open, its state's words and chips and its Agent Flow version follow
//   (`EnvironmentStatus`; kept in the page while folded, hidden, so a reader
//   of `data-environment-state` finds the state either way), then its panel:
//   "Agent Flow on <name>", where its icon comes from, the devices paired
//   with it with Revoke, "Pair another device", and "Remove from this
//   device".
//
// Its name opens its page (the devices page, or the Forbidden view when the
// gate refuses this device). Below the list, "Pair
// another Environment"; with none paired, "Pair this device". Both link to
// how to pair: an installed page has no address bar to reach it by.
//
// It reads the shell's homes (`shell/homes.tsx`) for each Environment's
// connection and its Offline mark, which holds through a retry's
// `connecting`.

import "./environments.css";
import { useState } from "react";
import { pathOf } from "../../router";
import { type EnvironmentHome, useHomes } from "../../shell/homes";
import { ShellLink } from "../../shell/ShellLink";
import { Dot } from "../../ui/Dot";
import { EnvironmentIcon } from "../../ui/EnvironmentIcon";
import { Icon } from "../../ui/Icon";
import { EnvironmentPanel } from "./EnvironmentPanel";
import { EnvironmentStatus } from "./EnvironmentStatus";
import { DOT_LOOK, type EnvironmentState, environmentStates, stateWords } from "./environmentState";

export function SidebarEnvironments() {
  const homes = useHomes();
  return (
    <section
      className="side-envs"
      aria-label="Environments"
      tabIndex={-1}
      data-sidebar-environments=""
    >
      {homes.length > 0 ? (
        <ul className="side-list">
          {environmentStates(homes).map(({ home, state }) => (
            <EnvironmentLine key={home.environment} home={home} state={state} />
          ))}
        </ul>
      ) : null}
      <PairEntry first={homes.length === 0} />
    </section>
  );
}

/** How to pair: "Pair this device" with none paired, else "Pair another Environment". */
function PairEntry({ first }: { first: boolean }) {
  const marker = first ? { "data-environments-how": "" } : { "data-environments-pair-another": "" };
  return (
    <ShellLink className="side-item" to={pathOf({ view: "environments" })} {...marker}>
      <Icon name="plus" />
      <span className="side-name">{first ? "Pair this device" : "Pair another Environment"}</span>
    </ShellLink>
  );
}

function EnvironmentLine({ home, state }: { home: EnvironmentHome; state: EnvironmentState }) {
  const [open, setOpen] = useState(false);
  const label = open ? `Close ${home.row.name}` : `Open ${home.row.name}'s devices`;
  const words = stateWords(state);
  return (
    <li className="side-env" data-sidebar-environment={home.environment}>
      <div className="side-env-head" data-environment-head="">
        <button
          type="button"
          className="side-item side-env-toggle"
          aria-expanded={open}
          aria-label={label}
          title={label}
          onClick={() => setOpen((was) => !was)}
          data-environment-toggle=""
        >
          <Icon name={open ? "chevron-down" : "chevron-right"} />
        </button>
        <ShellLink
          className="side-item side-env-name"
          to={pathOf({ view: "devices", environment: home.environment })}
          data-environment-open=""
        >
          <EnvironmentIcon kind={home.row.machineKind} />
          <span className="side-name" data-environment-name="">
            {home.row.name}
          </span>
        </ShellLink>
        <span
          className="side-env-dot"
          role="img"
          aria-label={words}
          title={words}
          data-environment-dot={state.kind}
        >
          <Dot state={DOT_LOOK[state.kind]} />
        </span>
      </div>
      <div className="side-meta side-env-meta" hidden={!open}>
        <EnvironmentStatus state={state} version={home.row.version} />
      </div>
      {open ? <EnvironmentPanel row={home.row} state={state} /> : null}
    </li>
  );
}
