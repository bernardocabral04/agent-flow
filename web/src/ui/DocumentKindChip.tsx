// What a Document is (ADR 0012), as a chip: a ticket, a RESOLVED file, an
// ADR, research, CONTEXT.md, the spec, or another document.

import type { DocumentKind } from "../generated/DocumentKind";
import { Chip } from "./Chip";

const DOCUMENT_KIND_WORDS: Readonly<Record<DocumentKind, string>> = {
  ticket: "ticket",
  resolved: "RESOLVED",
  adr: "ADR",
  research: "research",
  context: "CONTEXT.md",
  spec: "spec",
  other: "document",
};

/** What each kind means: the chip's title (CHIP-14). */
const DOCUMENT_KIND_MEANINGS: Readonly<Record<DocumentKind, string>> = {
  ticket: "Ticket: one of the effort's ticket files",
  resolved: "RESOLVED: the file holding a decision room's resolution, which its Record points at",
  adr: "ADR: an architecture decision record",
  research: "Research: a research document of the effort",
  context: "CONTEXT.md: the project's glossary",
  spec: "Spec: the effort's spec",
  other: "Document: another markdown file of the effort",
};

export function DocumentKindChip({ kind }: { readonly kind: DocumentKind }) {
  const words = DOCUMENT_KIND_WORDS[kind];
  return (
    <Chip title={DOCUMENT_KIND_MEANINGS[kind]} data-document-kind={kind}>
      {words}
    </Chip>
  );
}
