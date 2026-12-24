import { useEffect, useState } from "react";
import { events, request } from "./client";

/** One cache per Environment, re-fetched on that Environment's event stream (VW-2). */
const cacheByEnvironment = new Map<string, Map<string, unknown>>();

export function useModel<T>(environment: string, key: string): T | undefined {
  const cache = cacheByEnvironment.get(environment) ?? new Map<string, unknown>();
  cacheByEnvironment.set(environment, cache);
  const [model, setModel] = useState(cache.get(key) as T | undefined);
  useEffect(() => {
    const load = () =>
      request(environment, "model", { key }).then((fresh) => {
        cache.set(key, fresh);
        setModel(fresh as T);
      });
    load();
    const stream = events(environment);
    stream.onmessage = load;
    return () => stream.close();
  }, [environment, key, cache]);
  return model;
}
