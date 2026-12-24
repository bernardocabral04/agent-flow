// The page's one setting: its default Environment (ADR 0034 "Addresses"). A
// link without an Environment, `/e/<effort>`, opens the box's effort, so the
// default Environment is the box: the catalog row whose address is BOX_ADDRESS.
// The box serves its API at the Tailscale Service `svc:agent-flow`.
//
// A build may name another box address in `VITE_AGENT_FLOW_BOX` (Seam 2 points
// it at its test instance); a Release build leaves it unset.

/** The box's API address, an origin: the default Environment. */
export const BOX_ADDRESS: string =
  (import.meta.env.VITE_AGENT_FLOW_BOX as string | undefined) ??
  "https://agent-flow.tailce967b.ts.net";
