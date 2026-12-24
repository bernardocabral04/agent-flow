// A Document (VW-1; ADR 0012, 0034; spec "Documents and images"): one of an
// effort's Documents at `/e/<environment>/<effort>/documents/<ticket>/<document>`,
// inside the Shell, read-only. Ported from matt-board's
// `web/src/views/document/DocumentPage.tsx`.
//
// It renders only what the `document` route serves: the safe tree through
// <MdView> as React elements, never an HTML string. A line above it says what
// the Document is and whether the live file or the newest copy was served. A
// Document the daemon could not parse shows its error line instead, never a
// blank page. While its Environment is offline it shows the last state this
// device saw, with the offline Chip. The route is live: `useModel` fetches it again on each change of
// its effort, so a Document the effort stops listing turns into "No such
// Document" in place. The breadcrumbs are the top bar's; nothing here repeats
// them, nor the Document's headings.
import "./document.css";
import { type ReactNode, useState } from "react";
import { useModel } from "../../api/useModel";
import type { DocumentSource } from "../../generated/DocumentSource";
import type { EffortId } from "../../generated/EffortId";
import type { EnvironmentId } from "../../generated/EnvironmentId";
import { MdView } from "../../markdown/MdView";
import { pathOf } from "../../router";
import { ShellLink } from "../../shell/ShellLink";
import { Button } from "../../ui/Button";
import { Chip } from "../../ui/Chip";
import { DocumentKindChip } from "../../ui/DocumentKindChip";
import { Icon } from "../../ui/Icon";
import { OfflineChip } from "../../ui/OfflineChip";

/** Where the Document was served from, in words. */
const SOURCE_TEXT: Readonly<Record<DocumentSource, string>> = {
  live: "Live file",
  copy: "Newest copy (the live file is gone)",
};

export function Document({
  environment,
  effort,
  ticket,
  document,
}: {
  environment: EnvironmentId;
  effort: EffortId;
  ticket: string;
  document: string;
}) {
  const model = useModel(environment, { route: "document", effort, ticket, document });
  const back = pathOf({ view: "effort", environment, effort });
  const doc = model.data;
  const refusal = model.refusal;
  // Try again: the route asked afresh, its button held while it is asked.
  const [retrying, setRetrying] = useState(false);
  const retry = (): void => {
    setRetrying(true);
    void model.refresh().finally(() => setRetrying(false));
  };
  // Offline: the last state this device saw, said so (VW-4).
  const offline = model.connection?.kind === "offline" ? model.connection : null;

  let body: ReactNode;
  if (refusal?.code === "not-found") {
    // Not listed (never, or no longer), with no live file and no copy: not a stale page.
    body = (
      <div className="doc-notice" role="alert" data-document-missing="">
        <Icon name="file-text" />
        <span>No such Document: “{document}” is not one of this effort's Documents now.</span>
        <ShellLink className="btn btn-default btn-sm" to={back} data-document-back="">
          Back to the effort
        </ShellLink>
      </div>
    );
  } else if (doc === undefined) {
    body =
      refusal === undefined ? (
        <p className="doc-notice" role="status" data-document-loading="">
          {model.connection?.kind === "offline"
            ? "Offline: this Document was not seen on this device."
            : "Loading the Document…"}
        </p>
      ) : (
        <div className="doc-notice" role="alert" data-document-refused="">
          <Icon name="triangle-alert" />
          <span>Document did not load: {refusal.error}</span>
          <Button
            size="sm"
            onClick={retry}
            disabled={retrying}
            aria-busy={retrying}
            data-document-retry=""
          >
            <Icon name="refresh-cw" />
            Try again
          </Button>
        </div>
      );
  } else {
    const { kind, source, tree, error } = doc;
    body = (
      <article className="doc-article" aria-label="Document" data-document-article="">
        <section className="doc-meta" aria-label="About this Document" data-document-meta="">
          <Chip
            tone="outline"
            title="Read-only: the Board shows a Document, never edits it"
            data-document-read-only=""
          >
            <Icon name="lock" size="chip" />
            Read-only
          </Chip>
          <DocumentKindChip kind={kind} />
          <span className={`doc-source doc-source-${source}`} data-document-source={source}>
            {SOURCE_TEXT[source]}
          </span>
          {offline === null ? null : (
            <OfflineChip since={offline.since} needsRelease={offline.needsRelease} />
          )}
        </section>
        {refusal === undefined ? null : (
          <p className="doc-notice" role="alert" data-document-refused="">
            Not refreshed: {refusal.error}
          </p>
        )}
        {error === null ? null : (
          <p className="doc-notice" role="alert" data-document-error="">
            <Icon name="triangle-alert" />
            <span>{error}</span>
          </p>
        )}
        {tree === null ? null : tree.children.length === 0 ? (
          <p className="doc-notice" role="status" data-document-empty="">
            This Document is empty.
          </p>
        ) : (
          <MdView tree={tree} environment={environment} effort={effort} className="doc-body" />
        )}
      </article>
    );
  }

  return (
    <main
      className="doc"
      data-view="document"
      data-environment={environment}
      data-effort={effort}
      data-ticket={ticket}
      data-document={document}
    >
      {body}
    </main>
  );
}
