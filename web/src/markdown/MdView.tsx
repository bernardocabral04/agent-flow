// The safe-Markdown renderer (ADR 0002, 0012; spec "Documents and images"):
// React elements built from the safe tree the daemon sends beside every piece
// of agent prose and every Document (`MdRoot`). The page never parses
// Markdown and never builds an HTML string; text is always a React text
// child, so markup in a Record shows as the characters it is and runs
// nothing. Ported from matt-board's `web/src/markdown/MdView.tsx`.
//
// - Only the tree's node types render; anything else shows its text.
// - An external link (an http(s) URL, re-checked here) opens in a new tab with
//   no referrer and no opener.
// - A Document link (`MdHref` of kind `document`) stays inside the Board: it
//   goes to `/e/<environment>/<effort>/documents/<ticket>/<document>` through
//   the router, with no reload.
// - An image of the effort shows inside its text, scaled to fit; a paragraph
//   of nothing but images is a grid of them; a one-line rendering shows its
//   alt text. A click opens it full size (./ImageViewer), with the tree's
//   other images one arrow key away. Each image loads through its own media
//   ticket (`api/media.ts`); one the route refuses shows as "Image
//   unavailable", never a broken icon.
// - A ```mermaid fence is drawn as its diagram (./MermaidBlock).
// - A paragraph of two or more "Key: value" or "**Key:** value" lines (a
//   ticket's header) reads as a field list.
//
// Rendered prose carries `data-md`, so a phone check can tell an inline link
// in running text (exempt from 44 px) from a control.
//
//   <MdView tree={…} environment={…} effort={…} />            a Document, a Card body
//   <MdView tree={…} environment={…} effort={…} inline />     one line: a Card title in a list
//   <ImageGallery images={imagesOf(tree)} … label="Option A" />  pictures beside a control
// biome-ignore-all lint/suspicious/noArrayIndexKey: a node's position in the tree is its identity; a new tree replaces the old one whole
import "./markdown.css";
import {
  createContext,
  type ReactNode,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import type { EffortId } from "../generated/EffortId";
import type { EnvironmentId } from "../generated/EnvironmentId";
import type { ImageId } from "../generated/ImageId";
import type { MdBlock } from "../generated/MdBlock";
import type { MdHref } from "../generated/MdHref";
import type { MdInline } from "../generated/MdInline";
import type { MdRoot } from "../generated/MdRoot";
import { pathOf } from "../router";
import { ShellLink } from "../shell/ShellLink";
import { ImageViewer, unavailable, useImageUrl } from "./ImageViewer";
import { MermaidBlock } from "./MermaidBlock";

/** An image node. */
export type MdImage = Extract<MdInline, { type: "image" }>;

/** Any node of a tree. */
type MdNode = MdRoot | MdBlock | MdInline;

export interface MdViewProps {
  /** The safe tree (a model's `md` field, a Document's `tree`). */
  readonly tree: MdRoot;
  /** The Environment the tree came from: its images load from there. */
  readonly environment: EnvironmentId;
  /** The effort the tree belongs to: its Document links and images are that effort's. */
  readonly effort: EffortId;
  /**
   * One line of inline text (a Card title in a list, a NEXT cell): blocks are
   * flattened to their inline content, joined by spaces, inside a <span>, and
   * an image is its alt text. Default: blocks inside a <div>.
   */
  readonly inline?: boolean;
  /**
   * Links as links (default). False renders their text only: for prose inside
   * something already clickable, where a nested <a> or <button> is invalid.
   */
  readonly links?: boolean;
  readonly className?: string;
}

/** Where the tree came from. */
interface Where {
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
}
const WhereOf = createContext<Where | null>(null);

/** Whether links render as links in this tree (MdViewProps.links). */
const LinksOn = createContext(true);

/** How an image opens full size; null in a one-line rendering. */
interface ImageGroup {
  readonly open: (image: ImageId) => void;
  /** An image the route refused: the viewer steps over it. */
  readonly failed: (image: ImageId) => void;
}
const Images = createContext<ImageGroup | null>(null);

/** Any node with children: a block, an inline, a list item, a table row or cell, the root. */
interface Parent {
  readonly children: readonly unknown[];
}

/** Every image node of `node`, in reading order. */
export function imagesOf(node: MdNode | Parent, out: MdImage[] = []): MdImage[] {
  if ("type" in node && node.type === "image") out.push(node);
  else if ("children" in node) {
    for (const child of node.children) imagesOf(child as MdNode | Parent, out);
  }
  return out;
}

/** The images under `children` open full size, stepping through `images`. */
function ImageScope({
  where,
  images,
  children,
}: {
  where: Where;
  images: readonly MdImage[];
  children: ReactNode;
}) {
  // Which image is open, by id: a tree that changes under the viewer keeps it, or closes it when it is gone.
  const [opened, setOpened] = useState<ImageId | null>(null);
  const [failed, setFailed] = useState<ReadonlySet<ImageId>>(() => new Set());
  const viewable = useMemo(
    () =>
      images
        .filter((image) => !failed.has(image.image))
        .filter((image, i, all) => all.findIndex((other) => other.image === image.image) === i),
    [images, failed],
  );
  const index = opened === null ? -1 : viewable.findIndex((image) => image.image === opened);
  useEffect(() => {
    if (opened !== null && index === -1) setOpened(null);
  }, [opened, index]);
  const group = useMemo<ImageGroup>(
    () => ({
      open: (image) => setOpened(image),
      failed: (image) => setFailed((was) => (was.has(image) ? was : new Set([...was, image]))),
    }),
    [],
  );
  return (
    <Images.Provider value={group}>
      {children}
      {index === -1 ? null : (
        <ImageViewer
          environment={where.environment}
          effort={where.effort}
          images={viewable}
          index={index}
          onIndex={(i) => setOpened(viewable[i]?.image ?? null)}
          onClose={() => setOpened(null)}
        />
      )}
    </Images.Provider>
  );
}

/**
 * `images` alone, as a gallery that opens each full size: for prose shown
 * inline elsewhere (a Card option's button shows its images' alt text, and
 * the pictures sit under it).
 */
export function ImageGallery({
  images,
  environment,
  effort,
  className,
  label,
}: {
  readonly images: readonly MdImage[];
  readonly environment: EnvironmentId;
  readonly effort: EffortId;
  readonly className?: string;
  /** What the pictures belong to ("Option A"): the group is named "<label> pictures". */
  readonly label: string;
}) {
  const where = useMemo(() => ({ environment, effort }), [environment, effort]);
  if (images.length === 0) return null;
  return (
    <figure
      className={["md", className].filter(Boolean).join(" ")}
      data-md=""
      aria-label={`${label} pictures`}
    >
      <WhereOf.Provider value={where}>
        <ImageScope where={where} images={images}>
          <Gallery images={images} />
        </ImageScope>
      </WhereOf.Provider>
    </figure>
  );
}

export function MdView({
  tree,
  environment,
  effort,
  inline = false,
  links = true,
  className,
}: MdViewProps) {
  const cls = ["md", inline ? "md-inline" : null, className].filter(Boolean).join(" ");
  const where = useMemo(() => ({ environment, effort }), [environment, effort]);
  const images = useMemo(() => imagesOf(tree), [tree]);
  if (inline) {
    const parts: ReactNode[] = [];
    tree.children.forEach((block, i) => {
      if (i > 0) parts.push(" ");
      parts.push(<InlineBlock key={i} block={block} />);
    });
    return (
      <WhereOf.Provider value={where}>
        <LinksOn.Provider value={links}>
          <span className={cls} data-md="">
            {parts}
          </span>
        </LinksOn.Provider>
      </WhereOf.Provider>
    );
  }
  return (
    <WhereOf.Provider value={where}>
      <LinksOn.Provider value={links}>
        <div className={cls} data-md="">
          <ImageScope where={where} images={images}>
            {tree.children.map((block, i) => (
              <Block key={i} node={block} />
            ))}
          </ImageScope>
        </div>
      </LinksOn.Provider>
    </WhereOf.Provider>
  );
}

/** The plain text of any node, for an aria-label, a title attribute or a comparison. */
export function mdToText(node: MdNode): string {
  if (!("type" in node)) return node.children.map(mdToText).join("\n");
  switch (node.type) {
    case "text":
    case "inlineCode":
    case "code":
      return node.value;
    case "image":
      return node.alt;
    case "break":
      return "\n";
    case "thematicBreak":
      return "";
    case "blockquote":
      return node.children.map(mdToText).join("\n");
    case "list":
      return node.children.map((item) => item.children.map(mdToText).join("\n")).join("\n");
    case "table":
      return node.children
        .map((row) => row.children.map((cell) => cell.children.map(mdToText).join("")).join(" | "))
        .join("\n");
    case "paragraph":
    case "heading":
    case "emphasis":
    case "strong":
    case "link":
      return node.children.map(mdToText).join("");
  }
}

/**
 * A box that scrolls its own overflow (a wide code block or table): while it
 * does, it takes keyboard focus (tabindex 0), so the keyboard can scroll it
 * too; one that fits stays out of the Tab order.
 */
function ScrollBox({
  as,
  className,
  data,
  children,
}: {
  as: "pre" | "div";
  className?: string;
  /** Its `data-*` name, for Seam 2 (VW-5). */
  data: "md-code" | "md-table";
  children: ReactNode;
}) {
  const ref = useRef<HTMLElement | null>(null);
  const [scrolls, setScrolls] = useState(false);
  useLayoutEffect(() => {
    const el = ref.current;
    if (el === null) return;
    const measure = () =>
      setScrolls(el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  const Tag = as;
  return (
    <Tag
      ref={(el: HTMLElement | null) => {
        ref.current = el;
      }}
      className={className}
      tabIndex={scrolls ? 0 : undefined}
      {...{ [`data-${data}`]: "" }}
      data-md-scrolls={scrolls ? "" : undefined}
    >
      {children}
    </Tag>
  );
}

function InlineBlock({ block }: { block: MdBlock }) {
  if (block.type === "paragraph" || block.type === "heading") {
    return <Inlines nodes={block.children} />;
  }
  return <>{mdToText(block)}</>;
}

/** Images side by side in a grid; one image alone, wider. */
function Gallery({ images }: { images: readonly MdImage[] }) {
  return (
    <div
      className={images.length === 1 ? "md-gallery md-gallery-one" : "md-gallery"}
      data-md-gallery=""
    >
      {images.map((image, i) => (
        <ImageView key={i} node={image} />
      ))}
    </div>
  );
}

/** An image in running text or a gallery: a button opening it full size, or "Image unavailable". */
function ImageView({ node }: { node: MdImage }) {
  const group = useContext(Images);
  const where = useContext(WhereOf);
  const linksOn = useContext(LinksOn);
  // A one-line rendering asks no URL: it shows the alt text.
  const wanted = group === null || where === null ? null : node.image;
  const url = useImageUrl(where?.environment ?? "", where?.effort ?? "", wanted);
  // The URL whose load failed, not a flag: the same slot showing another image loads afresh.
  const [failedSrc, setFailedSrc] = useState<string | null>(null);
  // Every way it fails (the ticket refused, the route refused) leaves the
  // viewer's steps, so an arrow key never lands on it.
  const failed = url.kind === "failed" || (url.kind === "ready" && failedSrc === url.url);
  useEffect(() => {
    if (failed) group?.failed(node.image);
  }, [failed, group, node.image]);
  if (group === null) return <>{node.alt || "image"}</>;
  if (failed) {
    return (
      <span
        className="md-image-missing"
        role="img"
        aria-label={unavailable(node.alt)}
        data-md-image-unavailable=""
      >
        <span aria-hidden="true">{unavailable(node.alt)}</span>
      </span>
    );
  }
  if (url.kind === "loading") {
    return (
      <span
        className="md-image md-image-pending"
        role="img"
        aria-label={node.alt}
        aria-busy="true"
        data-md-image-pending=""
      />
    );
  }
  const src = url.url;
  const img = (
    <img
      className="md-image"
      src={src}
      alt={node.alt}
      title={node.alt || undefined}
      decoding="async"
      onError={() => setFailedSrc(src)}
      data-md-image={node.image}
    />
  );
  if (!linksOn) return img;
  return (
    <button
      type="button"
      className="md-image-open"
      aria-label={node.alt === "" ? "Open image" : `Open image: ${node.alt}`}
      onClick={() => group.open(node.image)}
      data-md-image-open=""
    >
      {img}
    </button>
  );
}

const ALIGN_CLASS = { left: "md-left", right: "md-right", center: "md-center" } as const;

/** Whether a paragraph holds images and nothing else but white space. */
function onlyImages(children: readonly MdInline[]): boolean {
  return (
    children.some((c) => c.type === "image") &&
    children.every(
      (c) =>
        c.type === "image" || c.type === "break" || (c.type === "text" && c.value.trim() === ""),
    )
  );
}

function Block({ node }: { node: MdBlock }): ReactNode {
  switch (node.type) {
    case "paragraph": {
      if (onlyImages(node.children)) {
        return <Gallery images={node.children.filter((c): c is MdImage => c.type === "image")} />;
      }
      const fields = fieldLines(node.children);
      if (fields !== null) return <FieldList fields={fields} />;
      return (
        <p>
          <Inlines nodes={node.children} />
        </p>
      );
    }
    case "heading": {
      const H = `h${Math.min(6, Math.max(1, node.depth))}` as
        | "h1"
        | "h2"
        | "h3"
        | "h4"
        | "h5"
        | "h6";
      return (
        <H>
          <Inlines nodes={node.children} />
        </H>
      );
    }
    case "code": {
      const block = (
        <ScrollBox as="pre" data="md-code">
          <code data-lang={node.lang ?? undefined}>{node.value}</code>
        </ScrollBox>
      );
      // A ```mermaid fence is drawn as its diagram, its code block one click away.
      return node.lang?.trim().toLowerCase() === "mermaid" ? (
        <MermaidBlock code={node.value} fallback={block} />
      ) : (
        block
      );
    }
    case "list": {
      const items = node.children.map((item, i) => (
        <li key={i}>
          {item.children.map((child, j) => (
            <Block key={j} node={child} />
          ))}
        </li>
      ));
      return node.ordered ? <ol start={node.start ?? undefined}>{items}</ol> : <ul>{items}</ul>;
    }
    case "blockquote":
      return (
        <blockquote>
          {node.children.map((child, i) => (
            <Block key={i} node={child} />
          ))}
        </blockquote>
      );
    case "table": {
      const [head, ...body] = node.children;
      const cells = (row: (typeof node.children)[number], Cell: "th" | "td") =>
        row.children.map((cell, i) => {
          const align = node.align[i];
          return (
            <Cell
              key={i}
              className={align === null || align === undefined ? undefined : ALIGN_CLASS[align]}
            >
              <Inlines nodes={cell.children} />
            </Cell>
          );
        });
      return (
        <ScrollBox as="div" className="md-table" data="md-table">
          <table>
            {head === undefined ? null : (
              <thead>
                <tr>{cells(head, "th")}</tr>
              </thead>
            )}
            <tbody>
              {body.map((row, i) => (
                <tr key={i}>{cells(row, "td")}</tr>
              ))}
            </tbody>
          </table>
        </ScrollBox>
      );
    }
    case "thematicBreak":
      return <hr />;
    default:
      // A node type this page does not know (a newer daemon): its text, never markup.
      return <p>{mdToText(node as MdNode)}</p>;
  }
}

interface Field {
  readonly key: string;
  readonly value: readonly MdInline[];
}

/** A field's key: a capitalised label of a few words, then ": ". */
const FIELD_KEY = /^([A-Z][A-Za-z -]{0,30}):[ \t]+/;
/** A bold field's key (`**Size:** M`): the label and its colon, all inside the bold. */
const BOLD_KEY = /^([A-Z][A-Za-z -]{0,30}):$/;

/** One line as a field: `Key: value`, or `**Key:** value`; null when it is neither. */
function fieldOf([first, ...rest]: readonly MdInline[]): Field | null {
  if (first?.type === "strong") {
    const match = BOLD_KEY.exec(first.children.map(mdToText).join("").trim());
    if (!match) return null;
    const [lead, ...tail] = rest;
    const value =
      lead?.type === "text"
        ? [{ type: "text" as const, value: lead.value.trimStart() }, ...tail]
        : rest;
    return { key: match[1] ?? "", value: value.filter((n) => n.type !== "text" || n.value !== "") };
  }
  if (first?.type !== "text") return null;
  const match = FIELD_KEY.exec(first.value);
  if (!match) return null;
  const after = first.value.slice(match[0].length);
  return {
    key: match[1] ?? "",
    value: after === "" ? rest : [{ type: "text", value: after }, ...rest],
  };
}

/**
 * A paragraph of two or more "Key: value" lines (a ticket's "Type: build",
 * "Status: open", "Blocked by: 03" header, or its bold "**Size:** M",
 * "**Follows:** VW-1" one) as its fields; null when any line is not one. Markdown joins such lines into one run of text, so they are
 * shown as a field list instead.
 */
function fieldLines(children: readonly MdInline[]): Field[] | null {
  const lines: MdInline[][] = [[]];
  for (const node of children) {
    if (node.type === "break") {
      lines.push([]);
      continue;
    }
    if (node.type !== "text") {
      lines[lines.length - 1]?.push(node);
      continue;
    }
    node.value.split("\n").forEach((part, i) => {
      if (i > 0) lines.push([]);
      if (part !== "") lines[lines.length - 1]?.push({ type: "text", value: part });
    });
  }
  const filled = lines.filter((line) => line.length > 0);
  if (filled.length < 2) return null;
  const fields: Field[] = [];
  for (const line of filled) {
    const field = fieldOf(line);
    if (field === null) return null;
    fields.push(field);
  }
  return fields;
}

function FieldList({ fields }: { fields: readonly Field[] }) {
  return (
    <dl className="md-fields" data-md-fields="">
      {fields.map((field, i) => (
        <div key={i}>
          <dt>{field.key}</dt>
          <dd>
            <Inlines nodes={field.value} />
          </dd>
        </div>
      ))}
    </dl>
  );
}

function Inlines({ nodes }: { nodes: readonly MdInline[] }) {
  return (
    <>
      {nodes.map((node, i) => (
        <Inline key={i} node={node} />
      ))}
    </>
  );
}

/** An external target: an absolute http(s) URL, as the daemon resolved it (re-checked here). */
function externalHref(url: string): string | null {
  if (!/^https?:\/\//i.test(url)) return null;
  try {
    const parsed = new URL(url);
    return parsed.protocol === "http:" || parsed.protocol === "https:" ? parsed.href : null;
  } catch {
    return null;
  }
}

function LinkTo({ href, children }: { href: MdHref; children: ReactNode }) {
  const where = useContext(WhereOf);
  if (href.kind === "external") {
    const url = externalHref(href.url);
    return url === null ? (
      children
    ) : (
      <a
        className="md-link md-external"
        href={url}
        target="_blank"
        rel="noopener noreferrer"
        referrerPolicy="no-referrer"
        data-md-link="external"
      >
        {children}
      </a>
    );
  }
  if (where === null) return children;
  const to = pathOf({
    view: "document",
    environment: where.environment,
    effort: where.effort,
    ticket: href.ticket,
    document: href.document,
  });
  return (
    <ShellLink className="md-link md-document" to={to} data-md-link="document">
      {children}
    </ShellLink>
  );
}

function Inline({ node }: { node: MdInline }): ReactNode {
  const linksOn = useContext(LinksOn);
  switch (node.type) {
    case "text":
      return node.value;
    case "inlineCode":
      return <code>{node.value}</code>;
    case "break":
      return <br />;
    case "emphasis":
      return (
        <em>
          <Inlines nodes={node.children} />
        </em>
      );
    case "strong":
      return (
        <strong>
          <Inlines nodes={node.children} />
        </strong>
      );
    case "image":
      return <ImageView node={node} />;
    case "link": {
      if (!linksOn) return <Inlines nodes={node.children} />;
      // Inside the <a>, an image is a plain picture: no button nested in a link.
      return (
        <LinkTo href={node.href}>
          <LinksOn.Provider value={false}>
            <Inlines nodes={node.children} />
          </LinksOn.Provider>
        </LinkTo>
      );
    }
    default:
      return mdToText(node as MdNode);
  }
}
