// "Open in T3": a thread in T3 Code, wherever a view offers one (a room's
// header, a node's detail, a Banner). The link's address is always the
// served web page, `<origin>/<environment id>/<thread id>`, in a new tab. On
// a device with the T3 Code desktop app (`useT3App`) a plain click opens the
// thread there instead, from this tab: the app's scheme leaves the page as it
// is, and no blank tab behind. A click with a modifier or the middle button,
// and Copy link, still take the web page. The title says which of the two a
// plain click opens. A view passes its own `data-*` attributes and class.

import type { MouseEvent } from "react";
import { useT3App } from "../api/client";
import { Icon } from "./Icon";

/** The app's address of the thread at `link`, each segment encoded as it was served. */
function appAddress(link: string): string {
  return `t3code://threads/${new URL(link).pathname.split("/").slice(-2).join("/")}`;
}

/** A click the browser itself opens in this tab: the first button, no modifier. */
function isPlain(event: MouseEvent): boolean {
  return event.button === 0 && !(event.metaKey || event.ctrlKey || event.shiftKey || event.altKey);
}

export interface OpenInT3Props {
  /** The thread's page in T3's web app, as the daemon serves it; nothing is drawn without one. */
  readonly link: string | null;
  /** Whose thread, for the title: `the room's thread`. */
  readonly thread: string;
  /** What else the title says of it. */
  readonly note?: string;
  readonly className: string;
  readonly [data: `data-${string}`]: string;
}

export function OpenInT3({ link, thread, note, className, ...data }: OpenInT3Props) {
  const app = useT3App();
  if (link === null) return null;
  const where = app ? "the T3 Code app" : "T3";
  const open = (event: MouseEvent): void => {
    if (!app || !isPlain(event)) return;
    event.preventDefault();
    window.location.assign(appAddress(link));
  };
  return (
    <a
      className={className}
      href={link}
      target="_blank"
      rel="noopener noreferrer"
      title={`Open ${thread} in ${where}${note === undefined ? "" : `: ${note}`}`}
      onClick={open}
      {...data}
    >
      Open in T3
      <Icon name="arrow-up-right" />
    </a>
  );
}
