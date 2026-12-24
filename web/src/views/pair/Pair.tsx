// The pairing page, `/environments/add#<API address>&<code>` (ADR 0034
// "Pairing", steps 2 and 3; spec "Environments"; User Stories 77 to 80, 94).
//
// It reads the address and the Pairing code from the link's `#`, which no
// request carries (so they never reach the page's host), asks `pair-info`
// with the code, and shows the daemon's hostname, Environment id and version.
// Bernardo names the Environment (its hostname by default) and this device,
// and confirms: `pairDevice` makes the key and redeems the code. Whether this
// device takes pushes is one choice for every Environment it pairs with (ADR
// 0035): a device that has none yet makes it here (the phone takes them by
// default), and it becomes the device's, sent to every Environment
// (`choosePushes`); a device that has one pairs with it, shown read-only,
// changed in Settings. Taking pushes asks for the permission to notify in
// the confirm's own tap (an iPhone asks only from a tap), so the device
// subscribes as it pairs; refused, it pairs anyway and says it takes no
// pushes until they are allowed in Settings. The code lives only in this
// page's memory: the `#` is cleared from the address bar and its history
// entry as soon as the page has read it, whatever follows (BST-4).
// The same page opens from a QR code's link ("Pair another device").
//
// A page with no link in its `#` (the installed iPhone page, which has no
// address bar and keeps its storage apart from Safari, so a tapped link or a
// scanned QR opens elsewhere) takes the link pasted instead: the same link
// `agent-flow pair` prints, read the same way, paired the same way. It shows
// how to pair beside it. A code the daemon refuses (used,
// lapsed) says so with its line; a gate that refuses this device shows the
// Forbidden view.

import "./pair.css";
import { type FormEvent, useEffect, useState } from "react";
import { pairDevice, pairInfo, Refused, Unreachable } from "../../api/client";
import { speaks } from "../../api/protocol";
import {
  allowNotifications,
  choosePushes,
  type Permission,
  useDeviceSettings,
} from "../../api/push";
import type { ErrorResponse } from "../../generated/ErrorResponse";
import type { PairInfoResponse } from "../../generated/PairInfoResponse";
import { Link, navigate } from "../../router";
import { Button } from "../../ui/Button";
import { Chip } from "../../ui/Chip";
import { Icon } from "../../ui/Icon";
import { useIsPhone } from "../../ui/useIsPhone";
import { HowToPair } from "../environments/HowToPair";
import { Forbidden } from "../forbidden/Forbidden";

/** The address and the code of a pairing link's `#`. */
export interface PairLink {
  readonly address: string;
  readonly code: string;
}

/** `#<API address>&<code>` as its parts; `null` when it is not one. */
export function readPairLink(hash: string): PairLink | null {
  const text = hash.startsWith("#") ? hash.slice(1) : hash;
  const at = text.lastIndexOf("&");
  if (at <= 0) return null;
  const address = text.slice(0, at);
  const code = text.slice(at + 1);
  if (!/^[A-Za-z0-9_-]{8,128}$/.test(code)) return null;
  try {
    const url = new URL(address);
    if (url.protocol !== "https:" && url.protocol !== "http:") return null;
    // An origin: no path, query or fragment.
    if (url.origin !== address) return null;
  } catch {
    return null;
  }
  return { address, code };
}

/** A pasted pairing link (the whole link, or its `#` part) as its parts; `null` when it is not one. */
export function readPastedLink(text: string): PairLink | null {
  const trimmed = text.trim();
  if (trimmed.startsWith("#")) return readPairLink(trimmed);
  try {
    return readPairLink(new URL(trimmed).hash);
  } catch {
    return null;
  }
}

/** A name for this device, from what the browser says it runs on. */
export function guessDeviceName(userAgent: string): string {
  if (/iPhone/.test(userAgent)) return "iPhone";
  if (/iPad/.test(userAgent)) return "iPad";
  if (/Android/.test(userAgent)) return "Android phone";
  if (/Macintosh|Mac OS X/.test(userAgent)) return "Mac";
  if (/Windows/.test(userAgent)) return "Windows PC";
  if (/Linux/.test(userAgent)) return "Linux PC";
  return "Browser";
}

/** Where the page stands. */
type Step =
  | { kind: "asking" }
  | { kind: "info"; info: PairInfoResponse }
  | { kind: "pairing"; info: PairInfoResponse }
  /** Paired, taking pushes, but notifications are not allowed: it says so. */
  | { kind: "unallowed"; info: PairInfoResponse; permission: Permission }
  | { kind: "refused"; line: string; info: PairInfoResponse | null }
  | { kind: "forbidden"; refusal: ErrorResponse };

/** A failed call as the page words it. */
function failure(error: unknown, address: string): { line: string } | { gate: ErrorResponse } {
  if (error instanceof Refused) {
    if (error.refusal.code === "gate") return { gate: error.refusal };
    return { line: error.refusal.error };
  }
  if (error instanceof Unreachable) return { line: `${address} did not answer.` };
  return { line: error instanceof Error ? error.message : String(error) };
}

export function Pair() {
  const [hadHash] = useState(() => location.hash !== "");
  const [link, setLink] = useState(() => readPairLink(location.hash));
  // Read once: the code leaves the address bar and this history entry now.
  useEffect(() => {
    if (location.hash !== "") history.replaceState(history.state, "", location.pathname);
  }, []);
  if (link === null) {
    return (
      <main className="pair" data-view="pair">
        <h1 className="pair-title">Pair this device</h1>
        {hadHash ? <p data-pair-error="">This link holds no address and Pairing code.</p> : null}
        <PasteLink onLink={setLink} />
        <HowToPair paste={false} />
      </main>
    );
  }
  return <PairWith link={link} />;
}

/** The field a pairing link is pasted into, where no link opened the page. */
function PasteLink({ onLink }: { onLink: (link: PairLink) => void }) {
  const [text, setText] = useState("");
  const [wrong, setWrong] = useState(false);
  const submit = (event: FormEvent): void => {
    event.preventDefault();
    const link = readPastedLink(text);
    // The code is never kept: the field empties once it is read.
    setText("");
    if (link === null) setWrong(true);
    else onLink(link);
  };
  return (
    <form className="pair-form" onSubmit={submit} data-pair-paste-form="">
      <label className="pair-field">
        <span>
          Or paste the link <code>agent-flow pair</code> printed
        </span>
        <input
          type="url"
          value={text}
          onChange={(event) => {
            setText(event.target.value);
            setWrong(false);
          }}
          autoComplete="off"
          spellCheck={false}
          required
          data-pair-paste=""
        />
      </label>
      {wrong ? (
        <p className="pair-refused" role="alert" data-pair-paste-error="">
          That is not a pairing link: it holds no address and Pairing code.
        </p>
      ) : null}
      <div>
        <Button type="submit" data-pair-paste-submit="">
          <Icon name="link" />
          Read the link
        </Button>
      </div>
    </form>
  );
}

function PairWith({ link }: { link: PairLink }) {
  const phone = useIsPhone();
  const [step, setStep] = useState<Step>({ kind: "asking" });
  const [environmentName, setEnvironmentName] = useState("");
  const [deviceName, setDeviceName] = useState(() => guessDeviceName(navigator.userAgent));
  const settings = useDeviceSettings();
  const [pushes, setPushes] = useState<boolean | null>(null);
  /** The device's choice when it has one, else the one made here. */
  const takesPushes = settings?.optIn ?? pushes ?? phone;

  useEffect(() => {
    let current = true;
    pairInfo(link.address, { code: link.code }).then(
      (info) => {
        if (!current) return;
        setEnvironmentName(info.hostname);
        setStep({ kind: "info", info });
      },
      (error: unknown) => {
        if (!current) return;
        const failed = failure(error, link.address);
        setStep(
          "gate" in failed
            ? { kind: "forbidden", refusal: failed.gate }
            : { kind: "refused", line: failed.line, info: null },
        );
      },
    );
    return () => {
      current = false;
    };
  }, [link]);

  if (step.kind === "forbidden") {
    return <Forbidden name={new URL(link.address).host} refusal={step.refusal} />;
  }

  const info = step.kind === "info" || step.kind === "pairing" ? step.info : null;
  const shown = info ?? (step.kind === "refused" || step.kind === "unallowed" ? step.info : null);

  const submit = (event: FormEvent): void => {
    event.preventDefault();
    if (info === null || settings === null || step.kind === "pairing") return;
    setStep({ kind: "pairing", info });
    // Asked first thing in the tap, and answered before the device subscribes.
    const allowed: Promise<Permission> = takesPushes
      ? allowNotifications().catch(() => "default" as const)
      : Promise.resolve("granted");
    const done = (permission: Permission): void => {
      if (permission === "granted") navigate("/");
      else setStep({ kind: "unallowed", info, permission });
    };
    allowed
      .then((permission) =>
        pairDevice(link.address, link.code, {
          environmentName: environmentName.trim() || info.hostname,
          deviceName: deviceName.trim() || guessDeviceName(navigator.userAgent),
          pushes: takesPushes,
        }).then(() => permission),
      )
      .then(
        (permission) => {
          // The first pairing's choice becomes the device's; a kept one stays.
          // One this browser did not keep sends it to Settings, which says the
          // device has not chosen and offers both choices.
          if (settings !== undefined) {
            done(permission);
            return;
          }
          choosePushes(takesPushes).then(
            () => done(permission),
            () => navigate("/settings"),
          );
        },
        (error: unknown) => {
          const failed = failure(error, link.address);
          if ("gate" in failed) setStep({ kind: "forbidden", refusal: failed.gate });
          else setStep({ kind: "refused", line: failed.line, info });
        },
      );
  };

  return (
    <main className="pair" data-view="pair">
      <h1 className="pair-title">Pair this device</h1>
      {step.kind === "asking" ? (
        <p className="pair-note" data-pair-asking="">
          Asking {link.address}…
        </p>
      ) : null}
      {shown === null ? null : (
        <dl className="pair-facts" data-pair-info="">
          <dt>Hostname</dt>
          <dd data-pair-hostname="">{shown.hostname}</dd>
          <dt>Environment</dt>
          <dd>
            <code data-pair-environment="">{shown.environment}</code>
          </dd>
          <dt>Agent Flow</dt>
          <dd>
            <Chip tone="sha" data-pair-version="">
              {shown.version}
            </Chip>{" "}
            {speaks(shown.protocol) ? null : (
              <Chip tone="outline" data-pair-needs-release="">
                <Icon name="triangle-alert" size="chip" />
                needs a Release
              </Chip>
            )}
          </dd>
          <dt>Address</dt>
          <dd>
            <code>{link.address}</code>
          </dd>
        </dl>
      )}
      {step.kind === "refused" ? (
        <div className="pair-refused" role="alert" data-pair-error="">
          <p>
            <Icon name="circle-alert" />
            {step.line}
          </p>
          <p className="pair-note">
            A Pairing code works once, for 10 minutes. Ask for a new link with{" "}
            <code>agent-flow pair</code> on the Environment, or "Pair another device" on a paired
            device.
          </p>
        </div>
      ) : null}
      {step.kind === "unallowed" ? (
        <p className="pair-note" role="status" data-pair-unallowed={step.permission}>
          {step.permission === "unsupported" ? (
            <>
              Paired with {step.info.hostname}. This browser takes no pushes: on an iPhone, add the
              Board to the home screen, then open it from there.{" "}
              <Link route={{ view: "home" }}>Open the Board</Link>.
            </>
          ) : (
            <>
              Paired with {step.info.hostname}. Notifications are not allowed on this device, so it
              takes no pushes yet: <Link route={{ view: "settings" }}>allow them in Settings</Link>,
              or <Link route={{ view: "home" }}>open the Board</Link>.
            </>
          )}
        </p>
      ) : info === null ? null : (
        <form className="pair-form" onSubmit={submit}>
          <label className="pair-field">
            <span>Name this Environment</span>
            <input
              type="text"
              value={environmentName}
              onChange={(event) => setEnvironmentName(event.target.value)}
              maxLength={64}
              required
              data-pair-name=""
            />
          </label>
          <label className="pair-field">
            <span>Name this device, as {info.hostname} lists it</span>
            <input
              type="text"
              value={deviceName}
              onChange={(event) => setDeviceName(event.target.value)}
              maxLength={64}
              required
              data-pair-device-name=""
            />
          </label>
          {settings === null ? null : settings === undefined ? (
            <label className="pair-check">
              <input
                type="checkbox"
                checked={takesPushes}
                onChange={(event) => setPushes(event.target.checked)}
                data-pair-pushes=""
              />
              <span>This device takes pushes from every Environment it pairs with</span>
            </label>
          ) : (
            <p className="pair-note" data-pair-pushes-kept={settings.optIn ? "on" : "off"}>
              {settings.optIn
                ? "This device takes pushes from every Environment it pairs with."
                : "This device takes no pushes from any Environment it pairs with."}{" "}
              <Link route={{ view: "settings" }}>Change it in Settings</Link>.
            </p>
          )}
          <div>
            <Button
              type="submit"
              disabled={settings === null || step.kind === "pairing"}
              data-pair-submit=""
            >
              <Icon name="link" />
              {step.kind === "pairing" ? "Pairing…" : "Pair this device"}
            </Button>
          </div>
        </form>
      )}
    </main>
  );
}
