//! Agent text as the safe Markdown subset (ADR 0002, 0012): a tree of
//! allowed nodes ([`MdRoot`]) the page renders as React elements, never an
//! HTML string, with Mermaid blocks passed through for the page to draw.
//! Relative links resolve against the text's base directory and the
//! effort's Documents ([`LinkContext`]).
//!
//! Ported from matt-board's `server/src/compiler/markdown.ts`. CommonMark
//! plus GFM tables is parsed by `pulldown-cmark`, then copied node by node
//! into the allowed set:
//!
//! - **Kept:** paragraphs, headings, emphasis, strong, inline code, code
//!   blocks (a fence's first word is its `lang`, so a `mermaid` block reaches
//!   the page as code for it to draw), lists, blockquotes, tables, thematic
//!   breaks, line breaks and links (a reference link as the link its
//!   definition gives; the definition itself shows nothing).
//! - **Raw HTML** and anything else outside the subset becomes its own
//!   source text, so `<script>` reads as `<script>`.
//! - **A link** keeps only an `http(s)` URL ([`WebLink`]) or a path to one of
//!   the effort's own Documents, which becomes a Board Document link; any
//!   other link (another scheme, `//host`, an unlisted file) becomes its text.
//! - **An image** whose path ends in an image type's extension becomes an
//!   image node naming its absolute path ([`ImageId`], ADR 0012); the parser
//!   never looks at the file. Any other image (`http(s)`, `data:`, another
//!   extension) becomes its source text.
//! - **Nesting** deeper than [`MAX_DEPTH`] comes back as its source text, so
//!   the page can render every tree it is given.

use std::ops::Range;

use agent_flow_schema::model::{
    DocumentRef, ImageId, MdAlign, MdBlock, MdHref, MdInline, MdListItem, MdRoot, MdTableCell,
    MdTableRow, WebLink,
};
use agent_flow_schema::vocab::{AbsPath, EffortId};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag};

/// What a link in agent text resolves against: the effort, its base
/// directory (the repo root for Record text, a Document's own directory for
/// a Document) and every node's Documents, so a link to a Document's path
/// becomes a link to the Document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkContext {
    /// The effort.
    pub effort: EffortId,
    /// The base of a relative path.
    pub base: AbsPath,
    /// Every Document a node lists.
    pub documents: Vec<DocumentRef>,
}

/// How deep containers (blockquotes, lists, list items, emphasis, strong,
/// links) may nest before the rest is source text.
pub const MAX_DEPTH: usize = 32;

/// The extensions an image of the effort may have (ADR 0012).
const IMAGE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "svg"];

/// `text` as the safe subset's tree. Pure; never fails: what is outside the
/// subset becomes plain text.
pub fn parse(text: &str, ctx: &LinkContext) -> MdRoot {
    let tree = Tree::of(text);
    let converter = Converter {
        text,
        ctx,
        tree: &tree,
    };
    MdRoot {
        children: converter.blocks(Tree::ROOT, 1),
    }
}

// ---------------------------------------------------------------------------
// The parsed tree: pulldown-cmark's events as an arena, so a deep input is
// neither built nor dropped by recursion.

#[derive(Debug)]
enum Kind {
    Root,
    Paragraph,
    Heading(u8),
    BlockQuote,
    Code(Option<String>),
    Html,
    List(Option<u64>),
    Item,
    Table(Vec<Option<MdAlign>>),
    TableHead,
    TableRow,
    TableCell,
    Emphasis,
    Strong,
    Link(String),
    Image(String),
    /// A container outside the subset (none is enabled): its source.
    Other,
    Text(String),
    InlineCode(String),
    Break,
    Rule,
}

#[derive(Debug)]
struct Node {
    kind: Kind,
    range: Range<usize>,
    children: Vec<usize>,
}

struct Tree {
    nodes: Vec<Node>,
}

impl Tree {
    const ROOT: usize = 0;

    fn of(text: &str) -> Tree {
        let mut tree = Tree {
            nodes: vec![Node {
                kind: Kind::Root,
                range: 0..text.len(),
                children: Vec::new(),
            }],
        };
        let mut open = vec![Tree::ROOT];
        for (event, range) in Parser::new_ext(text, Options::ENABLE_TABLES).into_offset_iter() {
            let parent = open.last().copied().unwrap_or(Tree::ROOT);
            let source = || text.get(range.clone()).unwrap_or_default().to_owned();
            let leaf = match event {
                Event::Start(tag) => {
                    let at = tree.add(parent, container(tag), range);
                    open.push(at);
                    continue;
                }
                Event::End(_) => {
                    if open.len() > 1 {
                        open.pop();
                    }
                    continue;
                }
                Event::Text(value) | Event::Html(value) | Event::InlineHtml(value) => {
                    Kind::Text(value.into_string())
                }
                Event::Code(value) => Kind::InlineCode(value.into_string()),
                Event::SoftBreak => Kind::Text("\n".to_owned()),
                Event::HardBreak => Kind::Break,
                Event::Rule => Kind::Rule,
                Event::InlineMath(_)
                | Event::DisplayMath(_)
                | Event::FootnoteReference(_)
                | Event::TaskListMarker(_) => Kind::Text(source()),
            };
            tree.add(parent, leaf, range);
        }
        tree
    }

    fn add(&mut self, parent: usize, kind: Kind, range: Range<usize>) -> usize {
        let at = self.nodes.len();
        self.nodes.push(Node {
            kind,
            range,
            children: Vec::new(),
        });
        if let Some(node) = self.nodes.get_mut(parent) {
            node.children.push(at);
        }
        at
    }

    fn node(&self, at: usize) -> Option<&Node> {
        self.nodes.get(at)
    }

    fn children(&self, at: usize) -> &[usize] {
        self.node(at).map_or(&[], |n| n.children.as_slice())
    }

    /// The text of every leaf under `at`, as one string (an image's alt).
    fn plain(&self, at: usize) -> String {
        let mut out = String::new();
        let mut todo = vec![at];
        while let Some(at) = todo.pop() {
            let Some(node) = self.node(at) else { continue };
            match &node.kind {
                Kind::Text(value) | Kind::InlineCode(value) => out.push_str(value),
                _ => todo.extend(node.children.iter().rev()),
            }
        }
        out
    }
}

fn container(tag: Tag<'_>) -> Kind {
    match tag {
        Tag::Paragraph => Kind::Paragraph,
        Tag::Heading { level, .. } => Kind::Heading(level as u8),
        Tag::BlockQuote(_) => Kind::BlockQuote,
        Tag::CodeBlock(CodeBlockKind::Fenced(info)) => Kind::Code(
            info.split_whitespace()
                .next()
                .filter(|lang| !lang.is_empty())
                .map(str::to_owned),
        ),
        Tag::CodeBlock(CodeBlockKind::Indented) => Kind::Code(None),
        Tag::HtmlBlock => Kind::Html,
        Tag::List(start) => Kind::List(start),
        Tag::Item => Kind::Item,
        Tag::Table(align) => Kind::Table(align.into_iter().map(alignment).collect()),
        Tag::TableHead => Kind::TableHead,
        Tag::TableRow => Kind::TableRow,
        Tag::TableCell => Kind::TableCell,
        Tag::Emphasis => Kind::Emphasis,
        Tag::Strong => Kind::Strong,
        Tag::Link { dest_url, .. } => Kind::Link(dest_url.into_string()),
        Tag::Image { dest_url, .. } => Kind::Image(dest_url.into_string()),
        _ => Kind::Other,
    }
}

fn alignment(align: Alignment) -> Option<MdAlign> {
    match align {
        Alignment::None => None,
        Alignment::Left => Some(MdAlign::Left),
        Alignment::Center => Some(MdAlign::Center),
        Alignment::Right => Some(MdAlign::Right),
    }
}

// ---------------------------------------------------------------------------
// The copy into the allowed set

struct Converter<'a> {
    text: &'a str,
    ctx: &'a LinkContext,
    tree: &'a Tree,
}

impl Converter<'_> {
    /// A node's own source text.
    fn source(&self, node: &Node) -> String {
        self.text
            .get(node.range.clone())
            .unwrap_or_default()
            .to_owned()
    }

    fn source_text(&self, node: &Node) -> Vec<MdInline> {
        vec![MdInline::Text {
            value: self.source(node),
        }]
    }

    fn blocks(&self, parent: usize, depth: usize) -> Vec<MdBlock> {
        self.tree
            .children(parent)
            .iter()
            .flat_map(|&child| self.block(child, depth))
            .collect()
    }

    fn block(&self, at: usize, depth: usize) -> Vec<MdBlock> {
        let Some(node) = self.tree.node(at) else {
            return Vec::new();
        };
        let nests = matches!(node.kind, Kind::BlockQuote | Kind::List(_));
        if nests && depth >= MAX_DEPTH {
            return vec![MdBlock::Paragraph {
                children: self.source_text(node),
            }];
        }
        let block = match &node.kind {
            Kind::Paragraph => MdBlock::Paragraph {
                children: self.inlines(at, depth + 1),
            },
            Kind::Heading(level) => MdBlock::Heading {
                depth: *level,
                children: self.inlines(at, depth + 1),
            },
            Kind::Code(lang) => {
                let mut value = self.tree.plain(at);
                if value.ends_with('\n') {
                    value.pop();
                }
                MdBlock::Code {
                    lang: lang.clone(),
                    value,
                }
            }
            Kind::List(start) => MdBlock::List {
                ordered: start.is_some(),
                start: start.map(|n| u32::try_from(n).unwrap_or(u32::MAX)),
                children: self
                    .tree
                    .children(at)
                    .iter()
                    .map(|&item| MdListItem {
                        children: self.item(item, depth + 2),
                    })
                    .collect(),
            },
            Kind::BlockQuote => MdBlock::Blockquote {
                children: self.blocks(at, depth + 1),
            },
            Kind::Table(align) => MdBlock::Table {
                align: align.clone(),
                children: self
                    .tree
                    .children(at)
                    .iter()
                    .map(|&row| self.row(row, depth))
                    .collect(),
            },
            Kind::Rule => MdBlock::ThematicBreak,
            Kind::Html => {
                let source = self.source(node);
                let value = source.trim_end_matches(['\n', '\r']).to_owned();
                MdBlock::Paragraph {
                    children: vec![MdInline::Text { value }],
                }
            }
            _ => MdBlock::Paragraph {
                children: self.source_text(node),
            },
        };
        vec![block]
    }

    /// A list item's blocks: a tight item's inline runs become paragraphs.
    fn item(&self, at: usize, depth: usize) -> Vec<MdBlock> {
        let mut out = Vec::new();
        let mut run: Vec<MdInline> = Vec::new();
        for &child in self.tree.children(at) {
            let inline = self.tree.node(child).is_some_and(|n| is_inline(&n.kind));
            if inline {
                run.extend(self.inline(child, depth + 1));
                continue;
            }
            if !run.is_empty() {
                out.push(MdBlock::Paragraph {
                    children: merge_text(std::mem::take(&mut run)),
                });
            }
            out.extend(self.block(child, depth));
        }
        if !run.is_empty() {
            out.push(MdBlock::Paragraph {
                children: merge_text(run),
            });
        }
        out
    }

    /// A table's row; its head's cells are its first row.
    fn row(&self, at: usize, depth: usize) -> MdTableRow {
        MdTableRow {
            children: self
                .tree
                .children(at)
                .iter()
                .map(|&cell| MdTableCell {
                    children: self.inlines(cell, depth + 3),
                })
                .collect(),
        }
    }

    fn inlines(&self, parent: usize, depth: usize) -> Vec<MdInline> {
        merge_text(
            self.tree
                .children(parent)
                .iter()
                .flat_map(|&child| self.inline(child, depth))
                .collect(),
        )
    }

    fn inline(&self, at: usize, depth: usize) -> Vec<MdInline> {
        let Some(node) = self.tree.node(at) else {
            return Vec::new();
        };
        let nests = matches!(node.kind, Kind::Emphasis | Kind::Strong | Kind::Link(_));
        if nests && depth >= MAX_DEPTH {
            return self.source_text(node);
        }
        match &node.kind {
            Kind::Text(value) => vec![MdInline::Text {
                value: value.clone(),
            }],
            Kind::InlineCode(value) => vec![MdInline::InlineCode {
                value: value.clone(),
            }],
            Kind::Break => vec![MdInline::Break],
            Kind::Emphasis => vec![MdInline::Emphasis {
                children: self.inlines(at, depth + 1),
            }],
            Kind::Strong => vec![MdInline::Strong {
                children: self.inlines(at, depth + 1),
            }],
            Kind::Link(url) => {
                let children = self.inlines(at, depth + 1);
                match link_href(url, self.ctx) {
                    Some(href) => vec![MdInline::Link { href, children }],
                    None => children,
                }
            }
            Kind::Image(url) => match image_id(url, &self.ctx.base) {
                Some(image) => vec![MdInline::Image {
                    image,
                    alt: self.tree.plain(at),
                }],
                None => self.source_text(node),
            },
            _ => self.source_text(node),
        }
    }
}

fn is_inline(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Text(_)
            | Kind::InlineCode(_)
            | Kind::Break
            | Kind::Emphasis
            | Kind::Strong
            | Kind::Link(_)
            | Kind::Image(_)
    )
}

/// Adjacent text nodes joined, so a tag between words reads as one run.
fn merge_text(nodes: Vec<MdInline>) -> Vec<MdInline> {
    let mut out: Vec<MdInline> = Vec::with_capacity(nodes.len());
    for node in nodes {
        match (out.last_mut(), node) {
            (Some(MdInline::Text { value: last }), MdInline::Text { value }) => {
                last.push_str(&value);
            }
            (_, node) => out.push(node),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Where a link or an image may go

/// Where a link may go: an `http(s)` URL stays external; a path to one of
/// the effort's Documents becomes its Board Document link; anything else is
/// not a link, and the caller keeps its text.
fn link_href(url: &str, ctx: &LinkContext) -> Option<MdHref> {
    let trimmed = url.trim();
    for scheme in ["http://", "https://"] {
        let prefix = trimmed.get(..scheme.len());
        if prefix.is_some_and(|p| p.eq_ignore_ascii_case(scheme)) {
            let rest = trimmed.get(scheme.len()..).unwrap_or_default();
            return WebLink::try_from(format!("{scheme}{rest}"))
                .ok()
                .map(|url| MdHref::External { url });
        }
    }
    let path = local_path(trimmed, &ctx.base)?;
    ctx.documents
        .iter()
        .find(|d| d.path.as_str() == path)
        .map(|d| MdHref::Document {
            ticket: d.ticket.clone(),
            document: d.document.clone(),
        })
}

/// The image an image target names: a path (absolute, or relative to
/// `base`) with an image type's extension. `None` for anything else (a
/// scheme such as `http(s)` or `data:`, another extension). Whether the file
/// exists is the image route's check.
fn image_id(url: &str, base: &AbsPath) -> Option<ImageId> {
    let path = local_path(url.trim(), base)?;
    let name = path.rsplit('/').next().unwrap_or_default();
    let (stem, extension) = name.rsplit_once('.')?;
    let known = IMAGE_EXTENSIONS
        .iter()
        .any(|e| e.eq_ignore_ascii_case(extension));
    if stem.is_empty() || !known {
        return None;
    }
    ImageId::try_from(base64url(path.as_bytes())).ok()
}

/// The absolute path a link target names, resolved against `base`, or
/// `None` for a target with a scheme, a `//host` target, an empty path or a
/// path that does not decode.
fn local_path(target: &str, base: &AbsPath) -> Option<String> {
    if has_scheme(target) || target.starts_with("//") {
        return None;
    }
    let path = target.split(['?', '#']).next().unwrap_or_default();
    if path.is_empty() {
        return None;
    }
    let decoded = percent_decode(path)?;
    if decoded.contains('\0') {
        return None;
    }
    Some(resolve(base.as_str(), &decoded))
}

/// Whether `target` opens with a URL scheme (`[A-Za-z][A-Za-z0-9+.-]*:`).
fn has_scheme(target: &str) -> bool {
    let Some(colon) = target.find(':') else {
        return false;
    };
    let scheme = target.get(..colon).unwrap_or_default();
    let mut chars = scheme.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}

/// `%XX` escapes decoded; `None` when one is malformed or the result is not
/// UTF-8.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if byte == b'%' {
            let hex = text.get(at + 1..at + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(byte);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `path` resolved against `base` and normalised: `.` and empty segments
/// dropped, `..` taking one off (never above `/`).
fn resolve(base: &str, path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    let start = if path.starts_with('/') { "" } else { base };
    for segment in start.split('/').chain(path.split('/')) {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            s => segments.push(s),
        }
    }
    format!("/{}", segments.join("/"))
}

/// `bytes` as base64url with no padding (RFC 4648 §5): an [`ImageId`].
fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let digit = |index: u32| char::from(ALPHABET[(index & 63) as usize]);
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (b(0) << 16) | (b(1) << 8) | b(2);
        out.push(digit(n >> 18));
        out.push(digit(n >> 12));
        if chunk.len() > 1 {
            out.push(digit(n >> 6));
        }
        if chunk.len() > 2 {
            out.push(digit(n));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "a table test fails on its first bad row"
    )]

    use agent_flow_schema::model::{DocTicket, DocumentKind, DocumentName};
    use serde_json::{Value, json};

    use super::*;

    const EFFORT: &str = "e-2026-12-12";

    fn doc(ticket: &str, path: &str) -> DocumentRef {
        let name = path.rsplit('/').next().unwrap();
        DocumentRef {
            kind: DocumentKind::Other,
            ticket: DocTicket::try_from(ticket).unwrap(),
            document: DocumentName::try_from(name).unwrap(),
            path: AbsPath::try_from(path).unwrap(),
        }
    }

    /// The repo `/r`, its CONTEXT.md and spec, and ticket 04's file.
    fn ctx(base: &str) -> LinkContext {
        LinkContext {
            effort: EffortId::try_from(EFFORT).unwrap(),
            base: AbsPath::try_from(base).unwrap(),
            documents: vec![
                doc("main", "/r/.scratch/e/CONTEXT.md"),
                doc("main", "/r/.scratch/e/spec.md"),
                doc("04", "/r/.scratch/e/issues/04-layout.md"),
            ],
        }
    }

    fn tree(text: &str) -> Value {
        serde_json::to_value(parse(text, &ctx("/r"))).unwrap()
    }

    fn para(children: Value) -> Value {
        json!({ "children": [{ "type": "paragraph", "children": children }] })
    }

    fn text(value: &str) -> Value {
        json!({ "type": "text", "value": value })
    }

    /// The image id of `path`: its base64url, no padding.
    fn image(path: &str, alt: &str) -> Value {
        use base64_url_for_tests as b64;
        json!({ "type": "image", "image": b64(path), "alt": alt })
    }

    fn base64_url_for_tests(path: &str) -> String {
        // An independent encoder: RFC 4648 §5 over the bytes, padding cut.
        const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let bits: String = path.bytes().map(|b| format!("{b:08b}")).collect();
        bits.as_bytes()
            .chunks(6)
            .map(|c| {
                let mut s = String::from_utf8(c.to_vec()).unwrap();
                while s.len() < 6 {
                    s.push('0');
                }
                ABC[usize::from_str_radix(&s, 2).unwrap()] as char
            })
            .collect()
    }

    #[test]
    fn the_allowed_blocks_come_back_as_their_nodes() {
        // from matt-board test/seam1/12-markdown-documents.test.ts
        // ("code blocks, lists, tables and the other allowed blocks")
        let rows: Vec<(&str, Value)> = vec![
            ("", json!({ "children": [] })),
            ("plain words", para(json!([text("plain words")]))),
            (
                "## Options",
                json!({ "children": [{ "type": "heading", "depth": 2, "children": [text("Options")] }] }),
            ),
            (
                "```ts\nconst tag = \"<b>\";\n```",
                json!({ "children": [{ "type": "code", "lang": "ts", "value": "const tag = \"<b>\";" }] }),
            ),
            (
                "```\nx\n```",
                json!({ "children": [{ "type": "code", "lang": null, "value": "x" }] }),
            ),
            (
                "    indented\n",
                json!({ "children": [{ "type": "code", "lang": null, "value": "indented" }] }),
            ),
            (
                "- one *em*\n- two **strong** `code`",
                json!({ "children": [{ "type": "list", "ordered": false, "start": null, "children": [
                    { "children": [{ "type": "paragraph", "children": [
                        text("one "), { "type": "emphasis", "children": [text("em")] }] }] },
                    { "children": [{ "type": "paragraph", "children": [
                        text("two "), { "type": "strong", "children": [text("strong")] },
                        text(" "), { "type": "inlineCode", "value": "code" }] }] }
                ] }] }),
            ),
            (
                "3. three\n4. four",
                json!({ "children": [{ "type": "list", "ordered": true, "start": 3, "children": [
                    { "children": [{ "type": "paragraph", "children": [text("three")] }] },
                    { "children": [{ "type": "paragraph", "children": [text("four")] }] }
                ] }] }),
            ),
            (
                "| Left | Right | Mid | None |\n|:-----|------:|:---:|---|\n| 1    | 2     | 3 | 4 |",
                json!({ "children": [{ "type": "table", "align": ["left", "right", "center", null], "children": [
                    { "children": [
                        { "children": [text("Left")] }, { "children": [text("Right")] },
                        { "children": [text("Mid")] }, { "children": [text("None")] }] },
                    { "children": [
                        { "children": [text("1")] }, { "children": [text("2")] },
                        { "children": [text("3")] }, { "children": [text("4")] }] }
                ] }] }),
            ),
            (
                "> quoted",
                json!({ "children": [{ "type": "blockquote", "children": [
                    { "type": "paragraph", "children": [text("quoted")] }] }] }),
            ),
            ("---", json!({ "children": [{ "type": "thematicBreak" }] })),
            (
                "one  \ntwo\nthree",
                para(json!([text("one"), { "type": "break" }, text("two\nthree")])),
            ),
            (
                "```mermaid\ngraph LR\n  a --> b\n```",
                json!({ "children": [{ "type": "code", "lang": "mermaid", "value": "graph LR\n  a --> b" }] }),
            ),
            ("~~not struck~~", para(json!([text("~~not struck~~")]))),
        ];
        for (input, want) in rows {
            assert_eq!(tree(input), want, "{input:?}");
        }
    }

    #[test]
    fn raw_html_and_scripts_come_back_as_their_text() {
        // from matt-board test/seam1/12-markdown-documents.test.ts
        // ("HTML tags, a script element and an image come back as text nodes only")
        let rows: Vec<(&str, Value)> = vec![
            (
                "<div onclick=\"steal()\">Hello <b>bold</b></div>",
                para(json!([text(
                    "<div onclick=\"steal()\">Hello <b>bold</b></div>"
                )])),
            ),
            (
                "<script>alert(\"x\")</script>",
                para(json!([text("<script>alert(\"x\")</script>")])),
            ),
            (
                "Layout <b>now</b>",
                para(json!([text("Layout <b>now</b>")])),
            ),
            (
                "and <img src=x onerror=alert(1)>",
                para(json!([text("and <img src=x onerror=alert(1)>")])),
            ),
            (
                "<details><summary>raw</summary>hidden</details>",
                para(json!([text(
                    "<details><summary>raw</summary>hidden</details>"
                )])),
            ),
        ];
        for (input, want) in rows {
            assert_eq!(tree(input), want, "{input:?}");
        }
    }

    #[test]
    fn a_link_keeps_only_a_web_url_or_one_of_the_efforts_documents() {
        // from matt-board test/seam1/12-markdown-documents.test.ts
        // ("links: effort files become Board Document links, http(s) stays,
        // anything else is text")
        let document = |ticket: &str, name: &str, label: &str| {
            json!({ "type": "link", "href": { "kind": "document", "ticket": ticket, "document": name },
                    "children": [text(label)] })
        };
        let external = |url: &str, label: &str| json!({ "type": "link", "href": { "kind": "external", "url": url }, "children": [text(label)] });
        let rows: Vec<(&str, Value)> = vec![
            (
                "[context](.scratch/e/CONTEXT.md)",
                para(json!([document("main", "CONTEXT.md", "context")])),
            ),
            (
                "[ticket](/r/.scratch/e/issues/04-layout.md#question)",
                para(json!([document("04", "04-layout.md", "ticket")])),
            ),
            (
                "[spaced](.scratch/e/./issues/../spec.md?x=1)",
                para(json!([document("main", "spec.md", "spaced")])),
            ),
            (
                "[encoded](.scratch/e/%43ONTEXT.md)",
                para(json!([document("main", "CONTEXT.md", "encoded")])),
            ),
            (
                "[site](https://example.com/a?b=1)",
                para(json!([external("https://example.com/a?b=1", "site")])),
            ),
            (
                "<https://example.com/>",
                para(json!([external(
                    "https://example.com/",
                    "https://example.com/"
                )])),
            ),
            (
                "[upper](HTTP://example.com/)",
                para(json!([external("http://example.com/", "upper")])),
            ),
            ("[bad](javascript:alert(1))", para(json!([text("bad")]))),
            ("[data](data:text/html,hi)", para(json!([text("data")]))),
            ("[mail](mailto:a@b.c)", para(json!([text("mail")]))),
            ("[proto](//evil.example/x)", para(json!([text("proto")]))),
            (
                "[user](https://u:p@example.com/)",
                para(json!([text("user")])),
            ),
            (
                "[missing](.scratch/e/missing.md)",
                para(json!([text("missing")])),
            ),
            ("[up](../../etc/passwd)", para(json!([text("up")]))),
            ("[anchor](#section)", para(json!([text("anchor")]))),
            ("[badpct](.scratch/e/%ZZ.md)", para(json!([text("badpct")]))),
            (
                "[nul](.scratch/e/CONTEXT.md%00)",
                para(json!([text("nul")])),
            ),
            (
                "[*em* link](.scratch/e/spec.md)",
                para(json!([{ "type": "link",
                    "href": { "kind": "document", "ticket": "main", "document": "spec.md" },
                    "children": [{ "type": "emphasis", "children": [text("em")] }, text(" link")] }])),
            ),
            (
                "[by reference][ctx] [dangling][nowhere]\n\n[ctx]: .scratch/e/spec.md",
                para(json!([
                    document("main", "spec.md", "by reference"),
                    text(" [dangling][nowhere]")
                ])),
            ),
        ];
        for (input, want) in rows {
            assert_eq!(tree(input), want, "{input:?}");
        }
    }

    #[test]
    fn relative_links_resolve_against_the_base() {
        // from matt-board test/seam1/12-markdown-documents.test.ts ("a listed
        // Document is served from the live file ... with its links rewritten":
        // a Document's links resolve against its own directory)
        let in_docs = ctx("/r/.scratch/e/docs");
        let got = serde_json::to_value(parse(
            "Read [the spec](../spec.md) and [ticket 04](../issues/04-layout.md).",
            &in_docs,
        ))
        .unwrap();
        let links: Vec<&Value> = got["children"][0]["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["type"] == "link")
            .map(|n| &n["href"]["document"])
            .collect();
        assert_eq!(links, [&json!("spec.md"), &json!("04-layout.md")]);
    }

    #[test]
    fn an_image_of_the_effort_becomes_an_image_node_any_other_its_text() {
        // from matt-board test/seam1/12-markdown-documents.test.ts and ADR 0012
        // ("What becomes an image")
        let rows: Vec<(&str, Value)> = vec![
            (
                "![logo](art/logo.png)",
                para(json!([image("/r/art/logo.png", "logo")])),
            ),
            (
                "![A *b*](/x/y.SVG)",
                para(json!([image("/x/y.SVG", "A b")])),
            ),
            (
                "![w](a.webp) ![g](b.gif) ![j](c.jpg) ![k](d.jpeg)",
                para(json!([
                    image("/r/a.webp", "w"),
                    text(" "),
                    image("/r/b.gif", "g"),
                    text(" "),
                    image("/r/c.jpg", "j"),
                    text(" "),
                    image("/r/d.jpeg", "k")
                ])),
            ),
            (
                "![ref][pic]\n\n[pic]: shots/one.png",
                para(json!([image("/r/shots/one.png", "ref")])),
            ),
            (
                "![logo](https://example.com/logo.png)",
                para(json!([text("![logo](https://example.com/logo.png)")])),
            ),
            (
                "![d](data:image/png;base64,AAAA)",
                para(json!([text("![d](data:image/png;base64,AAAA)")])),
            ),
            ("![doc](notes.md)", para(json!([text("![doc](notes.md)")]))),
            ("![dot](.png)", para(json!([text("![dot](.png)")]))),
            (
                "[![inner](a.png)](https://example.com/)",
                para(
                    json!([{ "type": "link", "href": { "kind": "external", "url": "https://example.com/" },
                    "children": [image("/r/a.png", "inner")] }]),
                ),
            ),
        ];
        for (input, want) in rows {
            assert_eq!(tree(input), want, "{input:?}");
        }
    }

    #[test]
    fn nesting_deeper_than_the_page_renders_comes_back_as_text() {
        // from matt-board test/seam1/12-markdown-documents.test.ts
        // ("nesting deeper than the web renders comes back as text")
        fn depth(node: &Value) -> usize {
            let kids = node
                .get("children")
                .and_then(Value::as_array)
                .map_or(0, |c| c.iter().map(depth).max().unwrap_or(0));
            1 + kids
        }
        fn all_text(node: &Value) -> String {
            let own = node
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let kids = node
                .get("children")
                .and_then(Value::as_array)
                .map_or_else(String::new, |c| c.iter().map(all_text).collect());
            own + &kids
        }
        let cases = [
            format!("{}deep", "> ".repeat(200)),
            format!("{}deep", "- ".repeat(200)),
            format!("{}deep{}", "*_".repeat(100), "_*".repeat(100)),
            format!("{}deep{}", "[".repeat(100), "](https://e.x/)".repeat(100)),
        ];
        for input in &cases {
            let got = tree(input);
            assert!(depth(&got) <= 80, "{input:.20}: depth {}", depth(&got));
            assert!(all_text(&got).contains("deep"), "{input:.20}");
        }
        // A very deep input never overflows the stack.
        let huge = format!("{}deep", ">".repeat(10_000));
        assert!(all_text(&tree(&huge)).contains("deep"));
    }

    #[test]
    fn the_tree_never_holds_markup_whatever_the_input() {
        // ADR 0002: the page never gets markup; raw HTML is text, a
        // definition shows nothing, a bad link is its text.
        let hostile = "<iframe src=x></iframe>\n\n<!-- c -->\n\n<?php x ?>\n\n\
            [a](javascript:x) [b](JAVASCRIPT:x) [c]( javascript:x ) <javascript:x>\n\n\
            [d]: javascript:x\n\n[d] ![e](javascript:x.png) <a href=\"javascript:x\">f</a>";
        let got = serde_json::to_value(parse(hostile, &ctx("/r"))).unwrap();
        let text = got.to_string();
        for kind in ["html", "definition", "image"] {
            assert!(
                !text.contains(&format!("\"type\":\"{kind}\"")),
                "{kind}: {text}"
            );
        }
        assert!(!text.contains("\"href\""), "{text}");
        assert!(text.contains("<iframe src=x></iframe>"), "{text}");
    }
}
