// The Sidebar (ADR 0007, 0028, 0031, 0034, 0044, 0050; CONTEXT "Sidebar"):
// the Board's permanent left column on the Mac, and the phone's drawer.
//
// - The efforts of every Environment in one flat list, in the compiler's
//   order (longest waiting first), then the broken ones. Each is one line
//   (ADR 0050): its Project mark with its State badge on the corner, its
//   `open` title, and its amber Count while anything waits on Bernardo. The
//   row's tooltip and accessible name carry what the line leaves out: the
//   Project's name, the Environment and the state (`Work / Acme · on The box
//   · working`), then the title and the Count's `N waiting on you`. Under the
//   open effort, its live rooms (every room not read-only), each only its
//   state dot and `Room NN · title`: the dot's accessible name is its state's
//   words, amber with its halo while it needs Bernardo, a still blue while
//   his Send is outstanding, pulsing once it is delivered and the room
//   marks itself working (CHIP-17).
// - The Environments, their paired devices and "Pair another device"
//   (ticket 78's SidebarEnvironments).
// - The Settled shelf, collapsed (ADR 0044), with the same one-line rows; a
//   Legacy effort is the folder with no badge and the `matt-board` chip.
// - The System / Dark / Light switch.
//
// Inside a room, on the Mac, it folds to a strip of efforts, each its 22 px
// mark with the same badge, two letters and its Count as a superscript; the
// toggle is this device's display state (`display`, read back as
// `home.sidebarFolded`). A fold the Environment did not save holds for the
// page and says so.

import { type ReactNode, useState } from "react";
import type { EffortModel } from "../generated/EffortModel";
import type { EffortProject } from "../generated/EffortProject";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { RoomSummary } from "../generated/RoomSummary";
import { JOIN, PHASE_WORDS, SETTLED_SHELF, WAITING_ON_YOU } from "../generated/words";
import { pathOf, type Route } from "../router";
import { AbandonedChip } from "../ui/AbandonedChip";
import { Button } from "../ui/Button";
import { Count } from "../ui/Count";
import { Dot, type DotState } from "../ui/Dot";
import { Icon } from "../ui/Icon";
import { LegacyChip } from "../ui/LegacyChip";
import { ProjectMark, type ProjectMarkSize } from "../ui/ProjectMark";
import {
  abbreviation,
  type BrokenRow,
  brokenState,
  cardState,
  type EffortRow,
  effortTitle,
  projectName,
  type RowState,
  rowName,
  rowTooltip,
  type SettledRow,
  settledState,
} from "./efforts";
import type { EnvironmentHome } from "./homes";
import { ShellLink } from "./ShellLink";
import { ThemeSwitch } from "./ThemeSwitch";

/** A room the Sidebar lists under the open effort: every room Bernardo can still answer. */
interface LiveRoom {
  readonly room: RoomSummary;
  readonly title: string;
  /**
   * Its dot: amber with its halo while it waits on Bernardo; while his Send
   * is outstanding a still blue (`sent`), pulsing once the Send is delivered
   * and the room's Record says it works (ADR 0050), as `RoomStatusChip`
   * reads it; else its node's phase.
   */
  readonly dot: DotState;
  /** Its state in words, as its node serves it (`stateText`, CHIP-17): the dot's accessible name. */
  readonly stateText: string;
}

/** The open effort's live rooms, in its model's order. */
export function liveRooms(effort: EffortModel): LiveRoom[] {
  return effort.rooms
    .filter((room) => room.readOnly === null)
    .map((room) => {
      const node = effort.nodes.find((n) => n.type === "ticket" && n.id === room.ticket);
      const ticket = node?.type === "ticket" ? node : undefined;
      const phase = node?.phase ?? "next";
      const dot: DotState =
        ticket?.needsYou === true
          ? "waiting"
          : room.outstanding !== null
            ? room.outstanding.delivered !== null && room.status === "working"
              ? "working"
              : "sent"
            : phase;
      return {
        room,
        title: ticket?.title ?? "",
        dot,
        stateText: ticket?.stateText ?? PHASE_WORDS[phase],
      };
    });
}

/** The fold toggle: present on a room's page, on the Mac. */
export interface FoldControl {
  readonly folded: boolean;
  readonly onToggle: () => void;
  /** The last write's refusal, in one line. */
  readonly error: string | null;
}

export interface SidebarProps {
  readonly route: Route;
  /** The route's Environment, when it names one. */
  readonly environment: EnvironmentId | null;
  readonly homes: readonly EnvironmentHome[];
  readonly efforts: readonly EffortRow[];
  readonly broken: readonly BrokenRow[];
  readonly settled: readonly SettledRow[];
  /** The open effort's live model, inside an effort. */
  readonly effort: EffortModel | undefined;
  readonly fold: FoldControl | null;
  /** The Environments and their devices (ticket 78). */
  readonly environments: ReactNode;
}

/** The open effort of a route, if any. */
function openEffortOf(route: Route): string | null {
  return "effort" in route ? route.effort : null;
}

/** The fold toggle, and the line saying a fold was not saved. */
function FoldToggle({ fold }: { fold: FoldControl }) {
  const label = fold.folded ? "Unfold the sidebar" : "Fold the sidebar";
  return (
    <>
      <Button
        variant="ghost"
        size="sm"
        className="side-toggle"
        onClick={fold.onToggle}
        aria-label={label}
        title={fold.error ?? label}
        data-fold-toggle=""
      >
        <Icon name={fold.folded ? "chevrons-right" : "chevrons-left"} />
        {fold.error === null ? null : <Icon name="triangle-alert" className="side-warn" />}
      </Button>
      <p
        className={fold.error === null || fold.folded ? "visually-hidden" : "side-note-line"}
        role="status"
        data-fold-error={fold.error === null ? undefined : ""}
      >
        {fold.error}
      </p>
    </>
  );
}

export function Sidebar(props: SidebarProps) {
  return props.fold?.folded === true ? <FoldedSidebar {...props} /> : <FullSidebar {...props} />;
}

/** An Environment's facts a row needs: its name, and whether it is offline now. */
interface Where {
  readonly name: string;
  readonly offline: boolean;
}

/** Where each row's Environment stands, by id: its name, else its id, and its Offline mark. */
function whereOf(homes: readonly EnvironmentHome[]): (environment: EnvironmentId) => Where {
  return (environment) => {
    const home = homes.find((h) => h.environment === environment);
    return { name: home?.row.name ?? environment, offline: (home?.offline ?? null) !== null };
  };
}

/** What a one-line row draws, open or folded: a line of the Sidebar. */
interface SideRow {
  readonly key: string;
  readonly environment: EnvironmentId;
  readonly effort: string;
  readonly project: EffortProject | null;
  /** The Project's name, or what names the effort without one. */
  readonly name: string;
  readonly title: string;
  readonly state: RowState;
  readonly waiting: number;
  /** The Environment's name for the tooltip; `null` for a Legacy effort. */
  readonly where: string | null;
}

/** An effort's card as a line. */
function effortLine(row: EffortRow, where: Where): SideRow {
  const { card } = row;
  return {
    key: `${row.environment}/${card.effort}`,
    environment: row.environment,
    effort: card.effort,
    project: card.project,
    name: projectName(card),
    title: effortTitle(card),
    state: cardState(card, where.offline),
    waiting: card.waiting.length,
    where: where.name,
  };
}

/** A broken effort as a line: no Project is known, so its id names it and the folder draws it. */
function brokenLine(row: BrokenRow, where: Where): SideRow {
  return {
    key: `${row.environment}/${row.broken.effort}`,
    environment: row.environment,
    effort: row.broken.effort,
    project: null,
    name: row.broken.effort,
    title: row.broken.effort,
    state: brokenState(row.broken, where.offline),
    waiting: 0,
    where: where.name,
  };
}

/** A Settled effort as a line; a Legacy one has no Environment. */
function settledLine(row: SettledRow, where: Where): SideRow {
  const { settled } = row;
  return {
    key: `${row.environment}/${settled.effort}`,
    environment: row.environment,
    effort: settled.effort,
    project: settled.project,
    name: projectName(settled),
    title: effortTitle(settled),
    state: settledState(settled, where.offline),
    waiting: 0,
    where: settled.environment === null ? null : where.name,
  };
}

/** A line's mark: the Project's, its State badge on the corner, named by the Project (DS-7). */
function LineMark({ line, size }: { line: SideRow; size?: ProjectMarkSize }) {
  return (
    <ProjectMark
      project={line.project}
      environment={line.environment}
      size={size}
      label={line.name}
      badge={line.state.badge}
    />
  );
}

/** A line's link attributes: its page, its tooltip and its accessible name (ADR 0050). */
function lineLink(line: SideRow) {
  const tooltip = rowTooltip(line.name, line.where, line.state);
  return {
    to: pathOf({ view: "effort", environment: line.environment, effort: line.effort }),
    title: tooltip,
    "aria-label": rowName(tooltip, line.title, line.waiting),
  };
}

function FullSidebar({
  route,
  environment,
  homes,
  efforts,
  broken,
  settled,
  effort,
  fold,
  environments,
}: SidebarProps) {
  const [shelfOpen, setShelfOpen] = useState(false);
  const openEffort = openEffortOf(route);
  const openRoom = route.view === "room" ? route.room : null;
  const loading = homes.length > 0 && homes.every((h) => h.home === undefined);
  const where = whereOf(homes);
  const isOpen = (line: SideRow) => openEffort === line.effort && line.environment === environment;

  return (
    <nav className="sidebar" aria-label="Sidebar" data-sidebar="" data-folded="false">
      <h2 className="side-h">Efforts</h2>
      {efforts.length === 0 && broken.length === 0 ? (
        <p className="side-empty">{loading ? "Loading…" : "No efforts yet"}</p>
      ) : null}
      <ul className="side-list">
        {efforts.map((row) => {
          const line = effortLine(row, where(row.environment));
          const here = isOpen(line);
          return (
            <li key={line.key}>
              <ShellLink
                className={`side-item side-row${here ? " side-cur" : ""}`}
                {...lineLink(line)}
                aria-current={here && route.view === "effort" ? "page" : undefined}
                data-sidebar-effort={line.key}
              >
                <LineMark line={line} />
                <span className="side-name" data-effort-title="">
                  {line.title}
                </span>
                {line.waiting > 0 ? (
                  <Count n={line.waiting} size="row" label={WAITING_ON_YOU} />
                ) : null}
              </ShellLink>
              {here && effort !== undefined && effort.effort === line.effort ? (
                <ul className="side-list">
                  {liveRooms(effort).map(({ room, title, dot, stateText }) => (
                    <li key={room.room}>
                      <ShellLink
                        className={`side-item side-sub${openRoom === room.room ? " side-cur" : ""}`}
                        to={pathOf({
                          view: "room",
                          environment: line.environment,
                          effort: line.effort,
                          room: room.room,
                        })}
                        aria-current={openRoom === room.room ? "page" : undefined}
                        data-sidebar-room={room.room}
                      >
                        <Dot state={dot} label={stateText} />
                        <span className="side-name">
                          Room {room.label}
                          {title === "" ? "" : `${JOIN}${title}`}
                        </span>
                      </ShellLink>
                    </li>
                  ))}
                </ul>
              ) : null}
            </li>
          );
        })}
        {broken.map((row) => {
          const line = brokenLine(row, where(row.environment));
          return (
            <li key={line.key}>
              <ShellLink
                className={`side-item side-row${isOpen(line) ? " side-cur" : ""}`}
                {...lineLink(line)}
                data-sidebar-effort={line.key}
              >
                <LineMark line={line} />
                <span className="side-name" data-effort-title="">
                  {line.title}
                </span>
              </ShellLink>
            </li>
          );
        })}
      </ul>

      <h2 className="side-h">Environments</h2>
      {environments}

      <div className="spacer" />
      <button
        type="button"
        className="side-item side-settled"
        aria-expanded={shelfOpen}
        onClick={() => setShelfOpen((open) => !open)}
        data-sidebar-settled-shelf=""
      >
        <Icon name={shelfOpen ? "chevron-down" : "chevron-right"} />
        <Icon name="archive" />
        <span className="side-name">{SETTLED_SHELF}</span>
        <Count n={settled.length} />
      </button>
      {shelfOpen ? (
        <ul className="side-list">
          {settled.map((row) => {
            const line = settledLine(row, where(row.environment));
            const { flags } = row.settled;
            return (
              <li key={line.key}>
                <ShellLink
                  className={`side-item side-row${isOpen(line) ? " side-cur" : ""}`}
                  {...lineLink(line)}
                  data-sidebar-settled={line.key}
                >
                  <LineMark line={line} />
                  <span className="side-name" data-effort-title="">
                    {line.title}
                  </span>
                  {flags.legacy ? <LegacyChip /> : null}
                  {!flags.legacy && flags.abandoned !== null ? (
                    <AbandonedChip abandoned={flags.abandoned} />
                  ) : null}
                </ShellLink>
              </li>
            );
          })}
        </ul>
      ) : null}
      <div className="side-foot">
        <ThemeSwitch />
        <ShellLink className="side-item" to={pathOf({ view: "settings" })} data-sidebar-settings="">
          Settings
        </ShellLink>
        {fold === null ? null : <FoldToggle fold={fold} />}
      </div>
    </nav>
  );
}

function FoldedSidebar({ route, environment, homes, efforts, broken, fold }: SidebarProps) {
  const openEffort = openEffortOf(route);
  const where = whereOf(homes);
  const lines = [
    ...efforts.map((row) => ({
      line: effortLine(row, where(row.environment)),
      subtitle: row.card.subtitle,
    })),
    ...broken.map((row) => ({ line: brokenLine(row, where(row.environment)), subtitle: null })),
  ];
  return (
    <nav className="sidebar sidebar-folded" aria-label="Sidebar" data-sidebar="" data-folded="true">
      <ul className="side-list">
        {lines.map(({ line, subtitle }) => {
          const here = openEffort === line.effort && line.environment === environment;
          const link = lineLink(line);
          return (
            <li key={line.key}>
              <ShellLink
                className={`side-item side-strip side-row${here ? " side-cur" : ""}`}
                {...link}
                // The strip shows no title, so its tooltip ends with it (never the Count).
                title={rowName(link.title, line.title, 0)}
                data-sidebar-effort={line.key}
              >
                <LineMark line={line} size="strip" />
                <span className="side-abbr" aria-hidden="true" data-effort-letters="">
                  {abbreviation(line.name, subtitle)}
                </span>
                {line.waiting > 0 ? (
                  <Count n={line.waiting} size="row" label={WAITING_ON_YOU} className="side-sup" />
                ) : null}
              </ShellLink>
            </li>
          );
        })}
      </ul>
      <div className="spacer" />
      {fold === null ? null : <FoldToggle fold={fold} />}
    </nav>
  );
}
