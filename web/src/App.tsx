// The app: the API layer and the browser store started once, presence kept,
// and the routed view inside the Shell (ticket 70 replaces the Shell stub).

import { useEffect, useRef } from "react";
import { startEnvironments } from "./api/client";
import { type Presence, type Shown, startPresence } from "./api/presence";
import { startPushes } from "./api/push";
import { startModels } from "./api/useModel";
import { navigate, Routed, useRoute, useRouteEnvironment } from "./router";
import { Shell } from "./shell/Shell";

export function App() {
  const route = useRoute();
  const environment = useRouteEnvironment(route);
  const shown: Shown | null =
    "effort" in route && typeof environment === "string"
      ? { environment, effort: route.effort }
      : null;
  const shownRef = useRef(shown);
  shownRef.current = shown;
  const presence = useRef<Presence | null>(null);

  useEffect(() => {
    let cancelled = false;
    const stops: (() => void)[] = [];
    void (async () => {
      const stopEnvironments = await startEnvironments();
      stops.push(stopEnvironments);
      if (cancelled) return stopAll();
      stops.push(startPushes(navigate));
      stops.push(await startModels());
      if (cancelled) return stopAll();
      const started = startPresence(() => shownRef.current);
      presence.current = started;
      stops.push(() => started.stop());
    })();
    function stopAll(): void {
      for (const stop of stops.splice(0).reverse()) stop();
      presence.current = null;
    }
    return () => {
      cancelled = true;
      stopAll();
    };
  }, []);

  const shownKey = shown === null ? "" : `${shown.environment}/${shown.effort}`;
  useEffect(() => {
    void shownKey;
    presence.current?.shownChanged();
  }, [shownKey]);

  return (
    <Shell>
      <Routed />
    </Shell>
  );
}
