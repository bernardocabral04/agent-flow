// The app bar (ADR 0007, 0024, 0028, 0044): across the top of every page, on
// the rail. On the Mac it holds the logo (a link home) and the breadcrumbs,
// an effort's one crumb reading `[mark] Project · title` (its Project mark
// aria-hidden beside the name). On the phone it is the header: the menu
// button (the drawer, ./PhoneMenu), the logo and where the page is,
// truncated at its end. On every page of an effort that reads as the
// breadcrumb does from the effort on: its mark, `Project · title`, then the
// page's own segment (`› Room NN · title`, a Document's name). The tab title
// reads the same words.
//
// The logo's cursor blinks while anything waits on Bernardo, in any paired
// Environment (the Needs-you signal, from the homes' cards); under reduced
// motion it never blinks (./../ui/Logo).

import { type RefObject, useEffect } from "react";
import type { EffortProject } from "../generated/EffortProject";
import type { EnvironmentId } from "../generated/EnvironmentId";
import { JOIN } from "../generated/words";
import { pathOf, type Route } from "../router";
import { Icon } from "../ui/Icon";
import { Logo } from "../ui/Logo";
import { ProjectMark } from "../ui/ProjectMark";
import { ShellLink } from "./ShellLink";

/** One breadcrumb: a link for every crumb but the last. */
export interface Crumb {
  readonly text: string;
  readonly to: string | null;
  /** The effort's crumb, which the phone header and the tab title read from. */
  readonly effort?: true;
  /** An effort's crumb, once its Project is known: its Project's mark before its name. */
  readonly mark?: CrumbMark;
}

/** The Project mark an effort's crumb draws. */
export interface CrumbMark {
  readonly project: EffortProject | null;
  readonly environment: EnvironmentId | null;
}

/** A crumb's Project mark, beside its name (so aria-hidden); none for another crumb. */
function CrumbMarkView({ crumb }: { crumb: Crumb | undefined }) {
  if (crumb?.mark === undefined) return null;
  return <ProjectMark project={crumb.mark.project} environment={crumb.mark.environment} />;
}

/** Between the effort's crumb and the page's own segment, in the phone header and the tab title. */
const CRUMB_SEP = " › ";

/**
 * Where the page is, as the phone header and the tab title read it: from the
 * effort's crumb on, when the page is an effort's, its mark with it;
 * otherwise the last crumb.
 */
function whereOf(crumbs: readonly Crumb[]): { text: string; mark: Crumb | undefined } {
  const from = crumbs.findIndex((crumb) => crumb.effort === true);
  if (from < 0) return { text: crumbs[crumbs.length - 1]?.text ?? "Home", mark: undefined };
  const words = crumbs.slice(from).map((crumb) => crumb.text);
  return { text: words.join(CRUMB_SEP), mark: crumbs[from] };
}

/** Where the phone's back link goes: one level up; `null` on home. */
export function backFor(route: Route): string | null {
  switch (route.view) {
    case "home":
      return null;
    case "effort":
    case "environments":
    case "settings":
      return pathOf({ view: "home" });
    case "pair":
    case "devices":
      return pathOf({ view: "environments" });
    case "room":
    case "document":
      return pathOf({ view: "effort", environment: route.environment, effort: route.effort });
  }
}

/** The phone header's menu button. */
export interface MenuControl {
  readonly open: boolean;
  readonly onOpen: () => void;
  readonly button: RefObject<HTMLButtonElement | null>;
}

export interface TopBarProps {
  readonly crumbs: readonly Crumb[];
  readonly phone: boolean;
  /** Something waits on Bernardo: the logo's cursor blinks. */
  readonly waiting: boolean;
  /** The phone's menu button; `null` on the Mac. */
  readonly menu: MenuControl | null;
}

export function TopBar({ crumbs, phone, waiting, menu }: TopBarProps) {
  const where = whereOf(crumbs);
  const here = where.text;
  const atHome = crumbs.length <= 1;

  useEffect(() => {
    document.title = atHome ? "Agent Flow" : `${here}${JOIN}Agent Flow`;
  }, [here, atHome]);

  const logo = (
    <ShellLink className="appbar-logo" to="/" aria-label="Agent Flow, home" data-home-link="">
      <Logo blinking={waiting} />
    </ShellLink>
  );

  if (phone) {
    return (
      <header className="appbar appbar-phone" data-appbar="">
        {menu === null ? null : (
          <button
            type="button"
            className="appbar-menu"
            ref={menu.button}
            onClick={menu.onOpen}
            aria-label="Menu"
            aria-haspopup="dialog"
            aria-expanded={menu.open}
            aria-controls="phone-menu"
            title="Menu (or swipe right)"
            data-menu-button=""
          >
            <Icon name="panel-left" size="action-lg" />
          </button>
        )}
        {logo}
        <span className="appbar-title" data-appbar-title="">
          {atHome ? null : (
            <>
              <CrumbMarkView crumb={where.mark} />
              <span className="appbar-title-text" data-crumb-text="">
                {here}
              </span>
            </>
          )}
        </span>
      </header>
    );
  }

  return (
    <header className="appbar" data-appbar="">
      {logo}
      <nav className="crumbs" aria-label="Breadcrumbs">
        <ol>
          {crumbs.map((crumb, index) => (
            <li key={`${crumb.to ?? "here"}:${crumb.text}`}>
              {index > 0 ? <Icon name="chevron-right" className="crumb-sep" /> : null}
              {crumb.to === null ? (
                <span className="crumb-here" aria-current="page">
                  <CrumbMarkView crumb={crumb} />
                  <span className="crumb-text" data-crumb-text="">
                    {crumb.text}
                  </span>
                </span>
              ) : (
                <ShellLink to={crumb.to}>
                  <CrumbMarkView crumb={crumb} />
                  <span className="crumb-text" data-crumb-text="">
                    {crumb.text}
                  </span>
                </ShellLink>
              )}
            </li>
          ))}
        </ol>
      </nav>
    </header>
  );
}
