// The Forbidden view: the gate's 403 (ADR 0005, 0007; spec "Environments"),
// drawn from the daemon's body. Ported from matt-board's 403 page
// (`server/src/http/forbidden-page.ts`, its spec `26-forbidden`): the device's
// name, its full StableID and the one Allowed-device line to copy, so adding a
// device takes one config line.
//
// The daemon words it in its one-line refusal (`crates/daemon/src/gate.rs`):
// "<name> (<StableID>) is not an Allowed device; to allow it, add the line
// `<StableID> <name>` to <path>". When whois named no device (no serve
// headers, Funnel, an unknown address) there is no line to add, and the view
// shows the refusal's line alone.
//
// The router shows it for an Environment whose gate refused this device
// (`client.ts`'s `forbidden`), and the pairing page for an address whose gate
// refused it before pairing.

import "./forbidden.css";
import { useState } from "react";
import { clientOf, useEnvironments } from "../../api/client";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import type { ErrorResponse } from "../../generated/ErrorResponse";
import { Button } from "../../ui/Button";
import { Icon } from "../../ui/Icon";

/** ADR 0007's facts, read from the gate's line. */
export interface Refusal403 {
  /** The device whois named. */
  readonly device: string;
  /** Its full StableID. */
  readonly stableId: string;
  /** The Allowed-device list's line that admits it. */
  readonly line: string;
  /** The Allowed-device list's path on the Environment. */
  readonly list: string;
}

const GATE_LINE =
  /^(.+) \(([^()\s]+)\) is not an Allowed device; to allow it, add the line `([^`]+)` to (.+)$/;

/** The device, its StableID, the line and the list, when the gate's line names them. */
export function readRefusal(refusal: ErrorResponse): Refusal403 | null {
  const found = GATE_LINE.exec(refusal.error);
  if (found === null) return null;
  const [, device = "", stableId = "", line = "", list = ""] = found;
  return { device, stableId, line, list };
}

export interface ForbiddenProps {
  /** The Environment, when this device has it in its catalog. */
  readonly environment?: EnvironmentId;
  /** Its name when it is not in the catalog yet (the pairing page: its address). */
  readonly name?: string;
  /** The daemon's 403 `gate` body. */
  readonly refusal: ErrorResponse;
}

export function Forbidden({ environment, name, refusal }: ForbiddenProps) {
  const rows = useEnvironments();
  const row = environment === undefined ? undefined : rows?.find((r) => r.id === environment);
  const shown = row?.name ?? name ?? "this Environment";
  const facts = readRefusal(refusal);
  const [copied, setCopied] = useState(false);

  const copy = (line: string): void => {
    void navigator.clipboard
      ?.writeText(line)
      .then(() => setCopied(true))
      .catch(() => setCopied(false));
  };

  return (
    <main className="forbidden" data-view="forbidden" data-environment={environment}>
      <h1 className="forbidden-title" data-forbidden-title="">
        <Icon name="ban" size="action-lg" />
        This device cannot open {shown}
      </h1>
      {facts === null ? (
        <p className="forbidden-why" data-forbidden-why="">
          {refusal.error}
        </p>
      ) : (
        <>
          <p className="forbidden-why">The gate does not know this device as an Allowed device.</p>
          <dl className="forbidden-facts">
            <dt>Device</dt>
            <dd data-forbidden-device="">{facts.device}</dd>
            <dt>StableID</dt>
            <dd>
              <code data-forbidden-stable-id="">{facts.stableId}</code>
            </dd>
          </dl>
          <p>
            To allow it, add this line to <code data-forbidden-list="">{facts.list}</code> on{" "}
            {row?.hostname ?? shown}:
          </p>
          <div className="forbidden-line">
            <pre data-forbidden-line="">{facts.line}</pre>
            <Button size="sm" onClick={() => copy(facts.line)} data-forbidden-copy="">
              <Icon name={copied ? "check" : "copy"} />
              {copied ? "Copied" : "Copy"}
            </Button>
          </div>
        </>
      )}
      {environment === undefined ? null : (
        <p>
          <Button onClick={() => void clientOf(environment)?.retry()} data-forbidden-retry="">
            <Icon name="refresh-cw" />
            Try again
          </Button>
        </p>
      )}
    </main>
  );
}
