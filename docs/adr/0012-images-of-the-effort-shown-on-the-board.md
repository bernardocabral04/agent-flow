---
status: accepted
ticket: none (Bernardo, 2026-10-24: "full support to display the image")
date: 2026-10-24
amends: 0002 (the safe Markdown subset), 0004 (copies), 0005 (what the Board serves)
---

# Images of the effort are shown on the Board

matt-flow now settles an effort's look in rooms (a Brand room, a Design-system room). Those rooms must show Bernardo logo directions, palettes and screen concepts, often made by `imagegen`. A Prototype could already embed images as `data:` URIs, but a Card could not show one. Neither could a Document such as `DESIGN.md` or an ADR. So an image is now a Markdown node: `![alt](path)` in any agent-written string or Document shows the picture when `path` is an image file of the effort. Clicking it opens it full size.

## The rules

- **What becomes an image.** `![alt](path)` or a reference image, when `path` is an absolute path or a path relative to the text's base directory, and it ends in `.png`, `.jpg`, `.jpeg`, `.webp`, `.gif` or `.svg`. The parser does not look at the file: a path outside the effort still becomes an image node, which the route refuses, so it shows as "Image unavailable". That is the repo root for Record text, and the Document's own directory for a Document. The compiler turns it into an `image` node with its `alt` and a Board image URL, `/api/efforts/<effort>/images/<base64url of the absolute path>`. Anything else stays its source text, as before: an http(s) image, a `data:` URI, or another extension. The Board never loads a picture from another host.
- **The image route serves only effort images.** `GET /api/efforts/:effortId/images/:image` sits behind the gate like every route. It decodes the path, and serves the live file only when its realpath is inside the effort's repo or its scratch dir. The file must be a regular file of at most 25 MB whose first bytes match its extension: PNG, JPEG, WebP or GIF signatures, or UTF-8 text holding an `<svg` element for `.svg`. When the live file is gone, it serves the newest copy any of the effort's Records holds. Refusals: no such effort, a bad segment, an extension outside the list (404). Outside the effort (403). Gone with no copy (404). Bytes that are not that image type (415). No refusal echoes the path.
- **An image response runs nothing, even opened on its own.** The Board's CSP is replaced on this route by `default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; sandbox`. An SVG opened in its own tab therefore has no script and an opaque origin, and as an `<img>` it runs no script anyway. No other site may frame an image. It also gets the extension's exact `Content-Type`, `nosniff`, `Cross-Origin-Resource-Policy: same-origin` and `Cache-Control: no-cache`. Its ETag comes from the file's identity, size and modification time, so a revisit is a 304 that reads no image bytes. Only the head of main's journal is read to find the effort's roots.
- **Only effort images, not only listed images.** The Document route serves only the Documents the compiler lists. The image route serves any image inside the effort's repo or scratch dir. Listing would mean parsing every Record and Document on each image request. An image is bytes that cannot act on this route. And the gate already keeps the route to Bernardo's Allowed devices. A crafted link can therefore show Bernardo a picture already in his repo, nothing more.
- **The command refuses a write that newly names a bad image.** A room patch or Status Record write may name an image in its text (`![…](path)`). If an image the Record did not name before is missing, outside the effort's repo and scratch dir, too large or not that image type, the command refuses the write with one line, as it does for a Document. A room then learns at once that Bernardo would see a broken picture. Only the writer's own text counts: Bernardo's answers and his thread entries, which a room records as he wrote them, are never checked, and neither is a plain label such as an explore row's option.
- **Copies keep images for replay (ADR 0004).** Every write copies into its Record's copies each image its text names, and each image named inside the Documents the Record points at, whenever the live file changed. The same rules apply as for Documents: only from inside the effort, one writer per copy, and only the latest version kept. A Finished effort replays with its pictures after `.scratch` is cleaned.
- **How the Board shows them.**
  - An image renders inside its text, scaled to fit.
  - A paragraph of nothing but images renders as a grid of them.
  - In a one-line rendering (a Card title in a list, a NEXT cell) an image shows as its alt text.
  - A click opens it full size in an overlay, with the alt as caption, the tree's other images one arrow key away, Esc or Close to leave, and the original one link away.
  - An image the route refuses shows as "Image unavailable" with its alt text, never as a broken icon.

## Considered options

- **Only inside Prototypes** (`data:` URIs in a self-contained page). Rejected as the only way. It works today, and stays, but a Card's options could not carry their own pictures, Documents could not show any, and every revision meant rebuilding a multi-megabyte page.
- **A separate `images` field on Cards and options.** Rejected. Markdown already reaches every string a room writes, Documents included, and ADR 0002 keeps Records free of layout.
- **Serving images from the prototype origin.** Rejected. The Board's CSP would have to admit that origin for images, and a sandbox CSP on the image route gives an opened SVG the same isolation on the Board's own origin.
- **Allowing http(s) images.** Rejected. Loading them would make Bernardo's devices fetch from hosts an agent chose (ADR 0005), and the Board's `img-src` stays `'self' blob:`.
- **Listing every image the compiler meets and serving only those**, like Documents. Rejected for the cost above, and because it adds no protection the gate does not already give.
- **Thumbnails made by the Board.** Rejected for now: no image library, and `imagegen` explores in WebP at low quality, so files stay small. The ETag keeps revisits cheap.
- **Raster only, no SVG.** Rejected. A Brand room's final logo is an SVG, and the sandbox CSP closes the one way an SVG could act.

## Consequences

- The safe subset (schema `markdown.ts`) gains `image`. The parser, the effort and room views, and the Document route all carry it. ADR 0002's "no images" now means "no images from outside the effort".
- `schema/src/routes.ts` gains the `image` route. `server/src/http/headers.ts` gains the image policy.
- The command's copies (`command/src/copies.ts`) cover images. Its write checks refuse a bad image newly named.
- `matt-board docs` says Card text may show images.
- The matt-flow IMAGES paragraph tells rooms to put each image on the Card that asks about it.
- Spec story 71 and "Safe Markdown" change to match.
