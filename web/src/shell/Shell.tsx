// The shell every page renders inside (ADR 0007, 0028; spec "The shell"). On
// the Mac: the app bar across the top, the Sidebar beside the page. On the
// phone (below 760 px): the app bar as the header, the Sidebar in its drawer
// (./PhoneMenu).
//
// The shell reads what it shows itself, through the API layer (VW-2): every
// paired Environment's home (./homes), and on an effort's pages that effort's
// live model, for its live rooms and the breadcrumbs. Views get only their
// route; a view showing the same model shares the one fetch.

import "../ui/ui.css";
import "./shell.css";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { useAction } from "../api/useAction";
import { useModel } from "../api/useModel";
import type { EffortModel } from "../generated/EffortModel";
import type { EnvironmentId } from "../generated/EnvironmentId";
import { JOIN } from "../generated/words";
import { pathOf, type Route, useRoute, useRouteEnvironment } from "../router";
import { useIsPhone } from "../ui/useIsPhone";
import { SidebarEnvironments } from "../views/environments/SidebarEnvironments";
import { effortName, mergeBroken, mergeEfforts, mergeSettled } from "./efforts";
import { type EnvironmentHome, HomesProvider, useHomes } from "./homes";
import { PhoneMenu, useMenuSwipe } from "./PhoneMenu";
import { type FoldControl, Sidebar } from "./Sidebar";
import { backFor, type Crumb, TopBar } from "./TopBar";

export function Shell({ children }: { readonly children?: ReactNode }) {
  return (
    <HomesProvider>
      <Frame>{children}</Frame>
    </HomesProvider>
  );
}

/** What the Sidebar says when its fold was not saved. */
const FOLD_NOT_SAVED = "Not saved on this Environment: the fold holds until the page reloads.";

/**
 * An effort's crumb as the shell knows it (ADR 0044): `[mark] Project ·
 * title`, from its live model, else its card or Settled row; its id, with no
 * mark, while neither is known.
 */
function effortCrumb(
  homes: readonly EnvironmentHome[],
  environment: EnvironmentId | null,
  effortId: string,
  model: EffortModel | undefined,
  to: string | null,
): Crumb {
  const home = homes.find((h) => h.environment === environment)?.home;
  const named =
    model !== undefined && model.effort === effortId
      ? model
      : (home?.efforts.find((c) => c.effort === effortId) ??
        home?.settled.find((c) => c.effort === effortId));
  if (named === undefined) return { text: effortId, to, effort: true };
  return {
    text: effortName(named),
    to,
    effort: true,
    mark: { project: named.project, environment },
  };
}

/** The breadcrumbs of a route. */
export function crumbsFor(
  route: Route,
  environment: EnvironmentId | null,
  homes: readonly EnvironmentHome[],
  model: EffortModel | undefined,
): Crumb[] {
  const home: Crumb = { text: "Home", to: pathOf({ view: "home" }) };
  const environments: Crumb = { text: "Environments", to: pathOf({ view: "environments" }) };
  switch (route.view) {
    case "home":
      return [{ text: "Home", to: null }];
    case "settings":
      return [home, { text: "Settings", to: null }];
    case "environments":
      return [home, { text: "Environments", to: null }];
    case "pair":
      return [home, environments, { text: "Pair this device", to: null }];
    case "devices":
      return [home, environments, { text: "Paired devices", to: null }];
    case "effort":
      return [home, effortCrumb(homes, environment, route.effort, model, null)];
    case "room":
    case "document": {
      const up = effortCrumb(
        homes,
        environment,
        route.effort,
        model,
        pathOf({ view: "effort", environment: route.environment, effort: route.effort }),
      );
      if (route.view === "document") return [home, up, { text: route.document, to: null }];
      const room = model?.rooms.find((r) => r.room === route.room);
      const node =
        room === undefined
          ? undefined
          : model?.nodes.find((n) => n.type === "ticket" && n.id === room.ticket);
      const title = node?.type === "ticket" ? `${JOIN}${node.title}` : "";
      return [home, up, { text: `Room ${route.room}${title}`, to: null }];
    }
  }
}

function Frame({ children }: { readonly children?: ReactNode }) {
  const route = useRoute();
  const routeEnvironment = useRouteEnvironment(route);
  const environment = typeof routeEnvironment === "string" ? routeEnvironment : null;
  const phone = useIsPhone();
  const homes = useHomes();

  // The Needs-you signal: anything waits on Bernardo in any paired Environment,
  // read from the homes' cards.
  const waiting = homes.some((h) => h.home?.efforts.some((card) => card.waiting.length > 0));

  const effortId = "effort" in route ? route.effort : "";
  const effort = useModel(effortId === "" ? null : environment, {
    route: "effort",
    effort: effortId,
  });

  // The fold, in a room on the Mac: this device's display state on the room's
  // Environment, optimistic from the click until its home says the same. A
  // refused or unreachable write keeps the choice for this page and says it
  // was not saved.
  const routeHome = homes.find((h) => h.environment === environment)?.home;
  const display = useAction(environment ?? "", "display");
  const [override, setOverride] = useState<boolean | null>(null);
  const [foldError, setFoldError] = useState<string | null>(null);
  const stored = routeHome?.sidebarFolded;
  useEffect(() => {
    if (override !== null && stored === override) setOverride(null);
  }, [stored, override]);
  const inRoom = route.view === "room" && !phone && environment !== null;
  const folded = inRoom ? (override ?? stored ?? true) : false;
  const fold: FoldControl | null = inRoom
    ? {
        folded,
        error: foldError,
        onToggle: () => {
          if (display.pending) return;
          const wanted = !folded;
          setOverride(wanted);
          setFoldError(null);
          void display.send({ body: { kind: "sidebar", folded: wanted } }).then((answer) => {
            if (answer !== undefined) return;
            setFoldError(FOLD_NOT_SAVED);
          });
        },
      }
    : null;

  // The phone's drawer: closed by any navigation, and gone on the Mac.
  const [menuOpen, setMenuOpen] = useState(false);
  const menuButton = useRef<HTMLButtonElement>(null);
  const closeMenu = useCallback(() => setMenuOpen(false), []);
  useMenuSwipe(phone, menuOpen, setMenuOpen);
  const menuShown = phone && menuOpen;

  // A new page opens at its top: the page area, not the window, scrolls.
  const page = useRef<HTMLDivElement>(null);
  const path = pathOf(route);
  useEffect(() => {
    void path;
    page.current?.scrollTo(0, 0);
    setMenuOpen(false);
  }, [path]);

  const sidebar = (
    <Sidebar
      route={route}
      environment={environment}
      homes={homes}
      efforts={mergeEfforts(homes)}
      broken={mergeBroken(homes)}
      settled={mergeSettled(homes)}
      effort={effort.data}
      fold={fold}
      environments={<SidebarEnvironments />}
    />
  );

  return (
    <div
      className={`shell ${phone ? "shell-phone" : "shell-mac"}${folded ? " shell-folded" : ""}`}
      data-shell=""
    >
      <div className="shell-bar" inert={menuShown}>
        <TopBar
          crumbs={crumbsFor(route, environment, homes, effort.data)}
          phone={phone}
          waiting={waiting}
          menu={
            phone ? { open: menuShown, onOpen: () => setMenuOpen(true), button: menuButton } : null
          }
        />
      </div>
      {phone ? null : sidebar}
      <div className="shell-page" ref={page} inert={menuShown}>
        {children}
      </div>
      {phone ? (
        <PhoneMenu
          open={menuShown}
          onClose={closeMenu}
          back={backFor(route)}
          returnFocus={menuButton}
        >
          {sidebar}
        </PhoneMenu>
      ) : null}
    </div>
  );
}
