// An Effort preview (ADR 0028; CONTEXT "Effort preview"): the effort graph in
// miniature, one row per Swimlane in the graph's order, each node a small
// block in its phase's colour, laid left to right by the depth the `home`
// route serves (`EffortPreview`); it computes no phase or lane. Colour is
// not its only signal: the whole preview is one image whose name says what it
// is, and the card beside it carries the effort's state in words.

import type { EffortPreview } from "../../generated/EffortPreview";
import type { PreviewNode } from "../../generated/PreviewNode";

/** A lane's nodes, by depth; nodes at one depth keep the served order. */
function laneNodes(preview: EffortPreview, lane: string): PreviewNode[] {
  return preview.nodes
    .filter((node) => node.lane === lane)
    .map((node, index) => ({ node, index }))
    .sort((a, b) => a.node.depth - b.node.depth || a.index - b.index)
    .map(({ node }) => node);
}

export function Preview({ preview, name }: { preview: EffortPreview; name: string }) {
  return (
    <div className="home-preview" role="img" aria-label={`${name}: effort preview`} data-preview="">
      {preview.lanes.map((lane) => (
        <div key={lane} className="home-preview-lane" data-lane={lane}>
          {laneNodes(preview, lane).map((node) => (
            <span
              key={node.id}
              className={`home-preview-node home-preview-${node.phase}`}
              data-preview-node={node.id}
              data-phase={node.phase}
            />
          ))}
        </div>
      ))}
    </div>
  );
}
