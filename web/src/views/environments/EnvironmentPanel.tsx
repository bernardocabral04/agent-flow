// One Environment's controls on this device (ADR 0034, pairing steps 1 and 6;
// spec "The shell", "Environments"): "Agent Flow on <name>", its Machine
// kind's icon and that it comes from T3 Code (ADR 0050), the devices
// paired with it (each with what it holds of that device's pushes, PSH-6, and
// each other one with Revoke), "Pair another device" with the
// link and its QR code, and "Remove from this device". The Sidebar opens it
// under an Environment's line; the Environment list and the devices page show
// it whole.
//
// A device's row (ADR 0042) is its name beside its icon (`laptop` for this
// device, `smartphone` for another), on one line, never broken inside a
// word: cut with an ellipsis only when it cannot fit, its full name then its
// tooltip. Its chips and Revoke are one group that follows the name when it
// fits and wraps, whole, under it when it does not.
//
// The devices are read through `useModel` (VW-2): live, or as this device last
// saw them while the Environment is offline. A revoke changes no topic of the
// event stream, so after one the list is shown anew, which fetches it again.
// Every send is disabled while the Environment is not online (VW-4).
// "Remove from this device" touches this browser only (BST-6).
//
// Revoke, "Pair another device" and Remove each swap their button for what
// follows it (a confirm row, the link). Focus goes with it: to the confirm
// button or "Done", and back to the button on Cancel or Done (DESIGN
// "Focus"), so the keyboard never drops to the page.

import { type RefObject, useEffect, useLayoutEffect, useRef, useState } from "react";
import { removeFromThisDevice } from "../../api/client";
import { useAction } from "../../api/useAction";
import { useModel } from "../../api/useModel";
import type { DeviceView } from "../../generated/DeviceView";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { PairCodeResponse } from "../../generated/PairCodeResponse";
import { navigate, useRoute } from "../../router";
import type { EnvironmentRow } from "../../store/environments";
import { Button } from "../../ui/Button";
import { DevicePushesChip } from "../../ui/DevicePushesChip";
import { EnvironmentIcon, machineKindOf, machineKindWord } from "../../ui/EnvironmentIcon";
import { Icon } from "../../ui/Icon";
import { ThisDeviceChip } from "../../ui/ThisDeviceChip";
import { timeText } from "../../ui/time";
import type { EnvironmentState } from "./environmentState";
import { HowToPair } from "./HowToPair";
import { QrCode } from "./QrCode";

export interface EnvironmentPanelProps {
  readonly row: EnvironmentRow;
  readonly state: EnvironmentState;
}

export function EnvironmentPanel({ row, state }: EnvironmentPanelProps) {
  const paired = state.kind !== "pair-again";
  return (
    <div className="env-panel" data-environment-panel={row.id}>
      <p className="env-meta">
        <span className="muted">Agent Flow on</span>
        <span className="mono" data-environment-hostname="">
          {row.hostname}
        </span>
      </p>
      <p className="env-machine" data-environment-machine={machineKindOf(row.machineKind)}>
        <EnvironmentIcon kind={row.machineKind} />
        <span>
          {machineKindWord(row.machineKind)}
          <span className="muted">: its icon comes from T3 Code</span>
        </span>
      </p>
      {state.kind === "clock" ? (
        <p className="env-line" data-environment-clock="">
          <Icon name="clock" />
          {state.line}. Set this device's clock, then it reconnects.
        </p>
      ) : null}
      {paired ? (
        <>
          <Devices environment={row.id} live={state.kind === "live"} />
          <PairAnother environment={row.id} />
        </>
      ) : (
        <HowToPair hostname={row.hostname} />
      )}
      <Remove row={row} />
    </div>
  );
}

/** Where focus goes after a swap: the control marked `data-focus-to` with that name. */
type FocusTarget = "trigger" | "confirm";

/**
 * Focus kept across a swap of `shown`: `focusTo` names the control to focus
 * once the swap has rendered, inside `area` (a `display: contents` wrapper).
 */
function useFocusSwap(shown: unknown): {
  area: RefObject<HTMLSpanElement | null>;
  focusTo: (target: FocusTarget) => void;
} {
  const area = useRef<HTMLSpanElement>(null);
  const wanted = useRef<FocusTarget | null>(null);
  useEffect(() => {
    void shown;
    const target = wanted.current;
    wanted.current = null;
    if (target === null) return;
    area.current?.querySelector<HTMLElement>(`[data-focus-to="${target}"]`)?.focus();
  }, [shown]);
  return {
    area,
    focusTo: (target) => {
      wanted.current = target;
    },
  };
}

/** The devices paired with it, each other one with Revoke. */
function Devices({ environment, live }: { environment: EnvironmentId; live: boolean }) {
  // A new key shows the list anew: `useModel` fetches an entry when first shown.
  const [shown, setShown] = useState(0);
  return (
    <DeviceList
      key={shown}
      environment={environment}
      live={live}
      afterRevoke={shown > 0}
      onRevoked={() => setShown((n) => n + 1)}
    />
  );
}

function DeviceList({
  environment,
  live,
  afterRevoke,
  onRevoked,
}: {
  environment: EnvironmentId;
  live: boolean;
  afterRevoke: boolean;
  onRevoked: () => void;
}) {
  const model = useModel(environment, { route: "devices" });
  const devices = model.data?.devices;
  // A revoked device's row, and its focused button, are gone: focus lands
  // on the list's heading instead of the page.
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (afterRevoke) heading.current?.focus();
  }, [afterRevoke]);
  return (
    <section className="env-devices" aria-label="Paired devices">
      <h3 className="env-h" ref={heading} tabIndex={-1} data-devices-heading="">
        Paired devices
      </h3>
      {devices === undefined ? (
        <p className="env-note">{live ? "Loading…" : "Not seen on this device yet."}</p>
      ) : (
        <ul className="env-list">
          {devices.map((device) => (
            <DeviceRow
              key={device.device}
              environment={environment}
              device={device}
              onRevoked={onRevoked}
            />
          ))}
        </ul>
      )}
    </section>
  );
}

function DeviceRow({
  environment,
  device,
  onRevoked,
}: {
  environment: EnvironmentId;
  device: DeviceView;
  onRevoked: () => void;
}) {
  const revoke = useAction(environment, "revoke");
  const [asking, setAsking] = useState(false);
  const { area, focusTo } = useFocusSwap(asking);
  const ask = (open: boolean): void => {
    focusTo(open ? "confirm" : "trigger");
    setAsking(open);
  };
  const confirm = (): void => {
    void revoke.send({ body: { device: device.device } }).then((answer) => {
      if (answer !== undefined) onRevoked();
      else ask(false);
    });
  };
  return (
    <li className="env-device" data-device={device.name} data-device-id={device.device}>
      <span className="env-device-name">
        <Icon name={device.current ? "laptop" : "smartphone"} />
        <DeviceName name={device.name} />
      </span>
      <span className="env-device-tail" data-device-tail="">
        <DevicePushesChip pushes={device.pushes} />
        {device.current ? (
          <ThisDeviceChip />
        ) : (
          <span className="env-swap" ref={area}>
            {asking ? (
              <span className="env-confirm">
                <Button
                  size="sm"
                  variant="danger"
                  onClick={confirm}
                  disabled={revoke.disabled || revoke.pending}
                  data-device-revoke-confirm=""
                  data-focus-to="confirm"
                >
                  Revoke {device.name}
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => ask(false)}
                  data-device-revoke-cancel=""
                >
                  Cancel
                </Button>
              </span>
            ) : (
              <Button
                size="sm"
                variant="danger"
                onClick={() => ask(true)}
                disabled={revoke.disabled}
                title={`End ${device.name}'s pairing: it must pair again to come back`}
                data-device-revoke=""
                data-focus-to="trigger"
              >
                Revoke
              </Button>
            )}
          </span>
        )}
      </span>
      {revoke.refusal === undefined ? null : (
        <p className="env-line env-error" role="alert">
          {revoke.refusal.error}
        </p>
      )}
    </li>
  );
}

/**
 * A device's name on one line: whole, or cut with an ellipsis when it cannot
 * fit, its full name then its tooltip (and only then).
 */
function DeviceName({ name }: { name: string }) {
  const label = useRef<HTMLSpanElement>(null);
  const [cut, setCut] = useState(false);
  useLayoutEffect(() => {
    // A new name is measured again, as a new width is.
    void name;
    const el = label.current;
    if (el === null) return;
    const measure = (): void => setCut(el.scrollWidth > el.clientWidth);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [name]);
  return (
    <span
      className="env-device-label"
      ref={label}
      title={cut ? name : undefined}
      data-device-name=""
    >
      {name}
    </span>
  );
}

/** "Pair another device": a Pairing code link and its QR code. */
function PairAnother({ environment }: { environment: EnvironmentId }) {
  const pairCode = useAction(environment, "pair-code");
  const [link, setLink] = useState<PairCodeResponse | null>(null);
  const { area, focusTo } = useFocusSwap(link);
  const ask = (): void => {
    void pairCode.send({ body: {} }).then((answer) => {
      if (answer !== undefined) focusTo("confirm");
      setLink(answer ?? null);
    });
  };
  const done = (): void => {
    focusTo("trigger");
    setLink(null);
  };
  return (
    <section className="env-pair-another">
      <span className="env-swap" ref={area}>
        {link === null ? (
          <Button
            size="sm"
            onClick={ask}
            disabled={pairCode.disabled || pairCode.pending}
            data-pair-another=""
            data-focus-to="trigger"
          >
            <Icon name="qr-code" />
            Pair another device
          </Button>
        ) : (
          <div className="env-pair-link" data-pair-link="">
            <QrCode link={link.link} label="The pairing link as a QR code" />
            <p className="env-note">
              Scan it with the other device, or open this link there. It works once, until{" "}
              {timeText(link.expiresAt)}.
            </p>
            <code className="env-link-text" data-pair-link-text="">
              {link.link}
            </code>
            <Button
              size="sm"
              variant="ghost"
              onClick={done}
              data-pair-link-close=""
              data-focus-to="confirm"
            >
              <Icon name="x" />
              Done
            </Button>
          </div>
        )}
      </span>
      {pairCode.refusal === undefined ? null : (
        <p className="env-line env-error" role="alert">
          {pairCode.refusal.error}
        </p>
      )}
    </section>
  );
}

/** "Remove from this device", asked once more before it acts. */
function Remove({ row }: { row: EnvironmentRow }) {
  const route = useRoute();
  const [asking, setAsking] = useState(false);
  const [removing, setRemoving] = useState(false);
  const { area, focusTo } = useFocusSwap(asking);
  const ask = (open: boolean): void => {
    focusTo(open ? "confirm" : "trigger");
    setAsking(open);
  };
  const remove = (): void => {
    setRemoving(true);
    // The Environment's line, and this button, go with it: focus lands on the
    // Sidebar's Environments instead of the page.
    void removeFromThisDevice(row.id).then(() => {
      document.querySelector<HTMLElement>("[data-sidebar-environments]")?.focus();
      if ("environment" in route && route.environment === row.id) navigate("/");
    });
  };
  return (
    <span className="env-swap" ref={area}>
      {asking ? (
        <fieldset className="env-confirm-block">
          <legend className="env-note">
            Remove {row.name} from this device? Its efforts stay on {row.hostname}; pairing again
            brings them back.
          </legend>
          <span className="env-confirm">
            <Button
              size="sm"
              variant="danger"
              onClick={remove}
              disabled={removing}
              data-environment-remove-confirm=""
              data-focus-to="confirm"
            >
              Remove
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => ask(false)}
              data-environment-remove-cancel=""
            >
              Cancel
            </Button>
          </span>
        </fieldset>
      ) : (
        <Button
          size="sm"
          variant="ghost"
          onClick={() => ask(true)}
          data-environment-remove=""
          data-focus-to="trigger"
        >
          <Icon name="trash-2" />
          Remove from this device
        </Button>
      )}
    </span>
  );
}
