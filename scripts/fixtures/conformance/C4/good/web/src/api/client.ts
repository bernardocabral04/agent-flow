import { ROUTES, type RouteId } from "../generated/routes";
import { environmentBase } from "../store/environments";
import { sign } from "./deviceKey";

/** The per-Environment client: paths only from generated/routes, every request signed (VW-3). */
export async function request(environment: string, route: RouteId, body?: unknown): Promise<unknown> {
  const { method, path } = ROUTES[route];
  const response = await fetch(`${await environmentBase(environment)}${path}`, {
    method,
    headers: await sign(environment, method, path),
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  return response.json();
}

export function events(environment: string): EventSource {
  return new EventSource(`/e/${environment}${ROUTES.events.path}`);
}
