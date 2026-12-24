// Settings, `/settings` (VW-1; spec "Settings"; ADR 0035): this device's own
// choices, top to bottom.
//
// - **Theme**: System, Dark or Light, kept by this browser (BST-1).
// - **Pushes**: whether this device takes pushes, one choice sent to every
//   Environment it pairs with (`api/push.ts`), first made at pairing. A device
//   paired before it kept one says it has not chosen, and offers both choices:
//   "No pushes" needs no permission; until it chooses, each Environment keeps
//   what it was paired with. Turning pushes on asks for the
//   permission to notify (from the tap: an iPhone asks only so), then each
//   Environment gets its own registration and subscription (SW-2). Beside it,
//   read-only, what each Environment holds of this device (`devices`: on, off,
//   or off because its subscription expired). A browser that takes no pushes,
//   or blocked them, says so; an iPhone takes them only once the page is on
//   its home screen.
// - **Quiet hours**: one span for this device, in a zone, sent to every
//   Environment with the opt-in: the zone they were saved in, which can
//   become this device's zone again. What is saved is what is shown. A device
//   that has not chosen its pushes chooses them first.
//
// An Offline environment gets either change when it is back, and the line that
// said so then says it was sent (`useSent`), or goes once another tab replaced
// the change. While a change is on its way (one waits for an Environment still
// connecting) the page says it is saving, and that control takes no second tap.

import "./settings.css";
import { type FormEvent, useEffect, useRef, useState } from "react";
import { useConnection, useEnvironments } from "../../api/client";
import {
  allowNotifications,
  type Delivery,
  NotAllowed,
  notificationsAllowed,
  onTaken,
  type Permission,
  permission,
  setPushes,
  setQuietHours,
  useDeviceSettings,
} from "../../api/push";
import { useModel } from "../../api/useModel";
import type { QuietHours } from "../../generated/QuietHours";
import { ThemeSwitch } from "../../shell/ThemeSwitch";
import type { EnvironmentRow } from "../../store/environments";
import type { DeviceSettings } from "../../store/settings";
import { Button } from "../../ui/Button";
import { DevicePushesChip } from "../../ui/DevicePushesChip";
import { Icon } from "../../ui/Icon";
import { OfflineChip } from "../../ui/OfflineChip";

/** The span offered before any is set. */
const DEFAULT_SPAN = { from: "22:00", to: "07:00" } as const;

/** This device's zone, as it names it. */
function deviceZone(): string {
  return Intl.DateTimeFormat().resolvedOptions().timeZone;
}

/** What the page says of this device's permission to notify. */
function permissionLine(state: Permission): string | null {
  switch (state) {
    case "unsupported":
      return "This browser takes no pushes. On an iPhone, add the Board to the home screen first, then open it from there.";
    case "denied":
      return "Notifications are blocked for this page. Allow them in this browser's settings to take pushes.";
    case "default":
      return "This device has not allowed notifications yet.";
    case "granted":
      return null;
  }
}

/** What a change says once sent: where it went, which Environments get it later, which refused it. */
interface Outcome {
  text: string;
  /** `all` when every Environment took it, `some` otherwise. */
  reach: "all" | "some";
}

function outcomeOf(delivery: Delivery): Outcome {
  const names = (list: Delivery): string => list.map((one) => one.client.row.name).join(", ");
  if (delivery.length === 0) return { text: "Saved on this device.", reach: "all" };
  const offline = delivery.filter((one) => one.outcome === "offline");
  const refused = delivery.flatMap((one) => (one.outcome === "refused" ? [one] : []));
  if (offline.length === 0 && refused.length === 0) {
    return { text: `Saved, and sent to ${names(delivery)}.`, reach: "all" };
  }
  const parts = ["Saved."];
  if (offline.length > 0) parts.push(`${names(offline)} gets it when it is back.`);
  for (const one of refused) parts.push(`${one.client.row.name} refused it: ${one.line}`);
  return { text: parts.join(" "), reach: "some" };
}

/** Whether `taken` holds what `change` chose: another tab may have replaced it since. */
function holds(taken: DeviceSettings, change: Partial<DeviceSettings>): boolean {
  const { optIn, quietHours } = change;
  if (optIn !== undefined && taken.optIn !== optIn) return false;
  if (quietHours === undefined) return true;
  const got = taken.quietHours;
  return (
    got?.from === quietHours?.from && got?.to === quietHours?.to && got?.zone === quietHours?.zone
  );
}

/** One change and how each Environment took it. */
interface Sent {
  change: Partial<DeviceSettings>;
  delivery: Delivery;
}

/**
 * What became of one change, kept current: an Environment that did not take
 * it (it was offline, or refused it) reads as sent once it takes that change
 * at its next connection. Nothing is said of a change another tab replaced: an
 * Environment that missed it gets the newer one.
 */
function useSent(): [Outcome | null, (sent: Sent | null) => void] {
  const [sent, setSent] = useState<Sent | null>(null);
  const settings = useDeviceSettings();
  // While rendering, not in an effect: the line is never painted, and never comes back.
  if (sent !== null && settings && !holds(settings, sent.change)) setSent(null);
  useEffect(
    () =>
      onTaken((environment, taken) =>
        setSent((now) =>
          now === null || !holds(taken, now.change)
            ? null
            : {
                ...now,
                delivery: now.delivery.map((one) =>
                  one.client.id === environment ? { client: one.client, outcome: "sent" } : one,
                ),
              },
        ),
      ),
    [],
  );
  return [sent === null ? null : outcomeOf(sent.delivery), setSent];
}

/** Why turning pushes on or off did not go, in one line. */
function failure(error: unknown): string {
  if (error instanceof NotAllowed) {
    return error.permission === "denied"
      ? "Notifications are blocked for this page."
      : "Notifications were not allowed.";
  }
  return "This device's choice was not kept: try again.";
}

export function Settings() {
  const rows = useEnvironments();
  const settings = useDeviceSettings();
  const [allowed, setAllowed] = useState<Permission>(permission);
  /** The choice a change in flight asks for, shown until it is kept. */
  const [wanted, setWanted] = useState<boolean | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [outcome, setSent] = useSent();
  /** Counts the changes sent, so each Environment's line reads its state again. */
  const [round, setRound] = useState(0);

  const takes = wanted ?? settings?.optIn ?? false;
  const quietHours = settings?.quietHours ?? null;
  const cannot = allowed === "unsupported" || allowed === "denied";

  const change = (on: boolean): void => {
    setWanted(on);
    setFailed(null);
    setSent(null);
    // `setPushes` asks for the permission first thing, still inside the tap.
    void setPushes(on)
      .then(
        (delivery) => setSent({ change: { optIn: on }, delivery }),
        (error: unknown) => setFailed(failure(error)),
      )
      .finally(() => {
        setAllowed(permission());
        setWanted(null);
        setRound((n) => n + 1);
      });
  };

  const allow = (): void => {
    void allowNotifications().then((state) => {
      setAllowed(state);
      if (state === "granted") void notificationsAllowed().finally(() => setRound((n) => n + 1));
    });
  };

  const line = permissionLine(allowed);
  return (
    <main className="settings" data-view="settings">
      <h1 className="settings-title">Settings</h1>

      <section className="settings-section" data-settings-section="theme">
        <h2 className="settings-heading">Theme</h2>
        <ThemeSwitch />
      </section>

      <section className="settings-section" data-settings-section="pushes">
        <h2 className="settings-heading">Pushes</h2>
        {line === null ? null : (
          <p className="settings-note" data-settings-permission={allowed}>
            {line}
          </p>
        )}
        {allowed === "default" ? (
          <div>
            <Button onClick={allow} data-settings-allow="">
              <Icon name="check" />
              Allow notifications
            </Button>
          </div>
        ) : null}
        {settings === undefined ? (
          <div className="settings-choose" data-settings-unchosen="">
            <p className="settings-note">
              This device has not chosen yet: each Environment keeps what it was paired with until
              you choose here, for every Environment it pairs with.
            </p>
            <div className="settings-choices">
              <Button
                onClick={() => change(true)}
                disabled={wanted !== null || cannot}
                data-settings-choose="on"
              >
                <Icon name="check" />
                Take pushes
              </Button>
              <Button
                onClick={() => change(false)}
                disabled={wanted !== null}
                data-settings-choose="off"
              >
                <Icon name="x" />
                No pushes
              </Button>
            </div>
          </div>
        ) : (
          <label className="settings-check">
            <input
              type="checkbox"
              checked={takes}
              disabled={settings === null || wanted !== null || (!takes && cannot)}
              onChange={(event) => change(event.target.checked)}
              data-settings-pushes=""
            />
            <span>This device takes pushes from every Environment it pairs with</span>
          </label>
        )}
        {wanted === null ? null : (
          <p className="settings-note" role="status" data-settings-pushes-saving="">
            Saving…
          </p>
        )}
        {failed === null ? null : (
          <p className="settings-failed" role="alert" data-settings-failed="">
            <Icon name="circle-alert" />
            {failed}
          </p>
        )}
        {outcome === null ? null : (
          <p className="settings-note" data-settings-pushes-sent={outcome.reach}>
            {outcome.text}
          </p>
        )}
        {rows === null || rows.length === 0 ? (
          <p className="settings-note" data-settings-none="">
            This device is not paired with any Environment yet.
          </p>
        ) : (
          <ul className="settings-list">
            {rows.map((row) => (
              <EnvironmentPushes key={row.id} row={row} round={round} />
            ))}
          </ul>
        )}
      </section>

      <section className="settings-section" data-settings-section="quiet">
        <h2 className="settings-heading">Quiet hours</h2>
        <p className="settings-note">
          Normal pushes to this device wait while they last, then one summary comes if anything
          still waits. An alarm still escalates at any hour.
        </p>
        {settings === undefined ? (
          <p className="settings-note" data-settings-quiet-unchosen="">
            Choose whether this device takes pushes first.
          </p>
        ) : null}
        {settings === null || settings === undefined ? null : (
          <QuietForm
            stored={quietHours}
            onSave={async (quiet) => {
              const delivery = await setQuietHours(quiet);
              setRound((n) => n + 1);
              return delivery;
            }}
          />
        )}
      </section>
    </main>
  );
}

/** One Environment's line: what it holds of this device's pushes, read-only. */
function EnvironmentPushes({ row, round }: { row: EnvironmentRow; round: number }) {
  const connection = useConnection(row.id);
  const devices = useModel(row.id, { route: "devices" });
  const me = devices.data?.devices.find((device) => device.current);
  const refresh = useRef(devices.refresh);
  refresh.current = devices.refresh;

  useEffect(() => {
    if (round > 0) void refresh.current();
  }, [round]);

  return (
    <li
      className="settings-row"
      data-settings-environment={row.id}
      data-settings-env-pushes={me?.pushes ?? "unknown"}
    >
      <span className="settings-name">{row.name}</span>
      {me === undefined ? null : <DevicePushesChip pushes={me.pushes} />}
      {connection?.kind === "offline" ? (
        <OfflineChip since={connection.since} needsRelease={connection.needsRelease} />
      ) : null}
    </li>
  );
}

/** The quiet hours' form: on or off, from and to, in this device's zone. */
function QuietForm({
  stored,
  onSave,
}: {
  stored: QuietHours | null;
  onSave: (quiet: QuietHours | null) => Promise<Delivery>;
}) {
  const [on, setOn] = useState(stored !== null);
  const [from, setFrom] = useState<string>(stored?.from ?? DEFAULT_SPAN.from);
  const [to, setTo] = useState<string>(stored?.to ?? DEFAULT_SPAN.to);
  const [saving, setSaving] = useState(false);
  const [became, setSent] = useSent();
  const [failed, setFailed] = useState(false);
  const outcome: Outcome | null = failed
    ? { text: "Not saved: this browser did not keep it. Try again.", reach: "some" }
    : became;
  /** The zone shown, and saved: the one they were saved in, else this device's. */
  const [zone, setZone] = useState<string>(stored?.zone ?? deviceZone);
  const here = deviceZone();

  const save = (event: FormEvent): void => {
    event.preventDefault();
    const quiet: QuietHours | null = on ? { from, to, zone } : null;
    setSaving(true);
    setSent(null);
    setFailed(false);
    void onSave(quiet)
      .then(
        (delivery) => setSent({ change: { quietHours: quiet }, delivery }),
        () => setFailed(true),
      )
      .finally(() => setSaving(false));
  };

  return (
    <form className="settings-form" onSubmit={save} data-settings-quiet="">
      <label className="settings-check">
        <input
          type="checkbox"
          checked={on}
          disabled={saving}
          onChange={(event) => setOn(event.target.checked)}
          data-settings-quiet-on=""
        />
        <span>Quiet hours on this device</span>
      </label>
      <div className="settings-span">
        <label className="settings-field">
          <span>From</span>
          <input
            type="time"
            value={from}
            required
            disabled={!on || saving}
            onChange={(event) => setFrom(event.target.value)}
            data-settings-quiet-from=""
          />
        </label>
        <label className="settings-field">
          <span>To</span>
          <input
            type="time"
            value={to}
            required
            disabled={!on || saving}
            onChange={(event) => setTo(event.target.value)}
            data-settings-quiet-to=""
          />
        </label>
      </div>
      {zone === here ? (
        <p className="settings-note">
          In <code data-settings-zone="">{zone}</code>, this device's zone.
        </p>
      ) : (
        <p className="settings-note">
          In <code data-settings-zone="">{zone}</code>, the zone they were saved in; this device is
          in <code>{here}</code>.{" "}
          <Button
            size="sm"
            variant="ghost"
            disabled={saving}
            onClick={() => setZone(here)}
            data-settings-zone-here=""
          >
            Use {here}
          </Button>
        </p>
      )}
      <div>
        <Button type="submit" disabled={saving} data-settings-quiet-save="">
          <Icon name="clock" />
          {saving ? "Saving…" : "Save quiet hours"}
        </Button>
      </div>
      {outcome === null ? null : (
        <p className="settings-note" data-settings-quiet-sent={outcome.reach}>
          {outcome.text}
        </p>
      )}
    </form>
  );
}
