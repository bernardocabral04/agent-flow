// Images and Prototypes through tickets (ADR 0012, 0034). An `<img>` or an
// `<iframe>` cannot carry the proof's header, so a signed `media-ticket`
// request mints a short-lived, single-use ticket and answers the URL that
// uses it (the `image` route, or the Prototype listener). The URL is asked
// each time a view shows the media, and never stored (BST-4).

import { useEffect, useState } from "react";
import type { EffortId } from "../generated/EffortId";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { Media } from "../generated/Media";
import { clientOf, Unreachable } from "./client";

/** A fresh URL, ticket included, for `media` of `effort` on `environment`. */
export async function mediaUrl(
  environment: EnvironmentId,
  effort: EffortId,
  media: Media,
): Promise<string> {
  const client = clientOf(environment);
  if (client === undefined) throw new Unreachable(environment);
  const answer = await client.call("media-ticket", { params: { effort }, body: { media } });
  return answer.url;
}

/** A URL for `media`, asked when shown; `undefined` until it comes, or when it cannot. */
export function useMediaUrl(
  environment: EnvironmentId,
  effort: EffortId,
  media: Media | null,
): string | undefined {
  const [url, setUrl] = useState<string | undefined>(undefined);
  const wanted = media === null ? null : JSON.stringify(media);
  useEffect(() => {
    setUrl(undefined);
    if (wanted === null) return;
    let current = true;
    mediaUrl(environment, effort, JSON.parse(wanted) as Media)
      .then((next) => {
        if (current) setUrl(next);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [environment, effort, wanted]);
  return url;
}
