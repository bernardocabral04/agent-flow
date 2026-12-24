// Every paired Environment's home, for the shell (ADR 0031: the Board shows
// every Environment as if local). Each Environment in the catalog gets one
// `HomeSource`, which reads its home through `useModel` (VW-2): live, or the
// last state this device saw while it is offline (VW-4). The shell's parts
// read them all, in the catalog's order, through `useHomes`.
//
// Each also carries its Offline mark (CONTEXT "Offline environment": its items
// stay in their cards, marked offline). The client goes back to `connecting`
// on every retry, so the mark is kept through `connecting` until the
// Environment answers (online, pair again or forbidden); a first `connecting`,
// with no Offline before it, carries none.

import { createContext, type ReactNode, useCallback, useContext, useEffect, useState } from "react";
import { type Connection, useEnvironments } from "../api/client";
import { useModel } from "../api/useModel";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { EpochMs } from "../generated/EpochMs";
import type { Home } from "../generated/Home";
import type { EnvironmentRow } from "../store/environments";

/** One Environment's home, as the shell reads it. */
export interface EnvironmentHome {
  readonly environment: EnvironmentId;
  /** Its catalog row. */
  readonly row: EnvironmentRow;
  /** Its home: live, or its last known state; `undefined` before either. */
  readonly home: Home | undefined;
  /** Where it stands; `null` before its client exists. */
  readonly connection: Connection | null;
  /** Its Offline mark, kept through a retry's `connecting`; `null` while it is not Offline. */
  readonly offline: OfflineMark | null;
}

/** An Offline environment's mark: since when this device last reached it, and why. */
export interface OfflineMark {
  readonly since: EpochMs | null;
  readonly needsRelease: boolean;
}

/** The Offline mark after `connection`, given the one before it. */
export function offlineMark(
  was: OfflineMark | null,
  connection: Connection | null,
): OfflineMark | null {
  switch (connection?.kind) {
    case "offline":
      return was !== null &&
        was.since === connection.since &&
        was.needsRelease === connection.needsRelease
        ? was
        : { since: connection.since, needsRelease: connection.needsRelease };
    case "connecting":
    case undefined:
      return was;
    default:
      return null;
  }
}

interface Read {
  home: Home | undefined;
  connection: Connection | null;
  offline: OfflineMark | null;
}

const HomesContext = createContext<readonly EnvironmentHome[] | null>(null);

/** Reads one Environment's home and reports each change. */
function HomeSource({
  environment,
  report,
}: {
  environment: EnvironmentId;
  report: (environment: EnvironmentId, read: Omit<Read, "offline">) => void;
}) {
  const model = useModel(environment, { route: "home" });
  useEffect(() => {
    report(environment, { home: model.data, connection: model.connection });
  }, [environment, model.data, model.connection, report]);
  return null;
}

/** Holds every Environment's home for the shell below it. */
export function HomesProvider({ children }: { readonly children?: ReactNode }) {
  const rows = useEnvironments();
  const [reads, setReads] = useState<ReadonlyMap<EnvironmentId, Read>>(new Map());
  const report = useCallback((environment: EnvironmentId, read: Omit<Read, "offline">) => {
    setReads((previous) => {
      const was = previous.get(environment);
      if (was?.home === read.home && was?.connection === read.connection) return previous;
      const next = new Map(previous);
      next.set(environment, {
        ...read,
        offline: offlineMark(was?.offline ?? null, read.connection),
      });
      return next;
    });
  }, []);
  const homes = (rows ?? []).map(
    (row): EnvironmentHome => ({
      environment: row.id,
      row,
      home: reads.get(row.id)?.home,
      connection: reads.get(row.id)?.connection ?? null,
      offline: reads.get(row.id)?.offline ?? null,
    }),
  );
  return (
    <HomesContext.Provider value={homes}>
      {(rows ?? []).map((row) => (
        <HomeSource key={row.id} environment={row.id} report={report} />
      ))}
      {children}
    </HomesContext.Provider>
  );
}

/** Every paired Environment's home, in the catalog's order. */
export function useHomes(): readonly EnvironmentHome[] {
  return useContext(HomesContext) ?? [];
}
