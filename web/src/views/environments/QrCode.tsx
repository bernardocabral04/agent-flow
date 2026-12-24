// A Pairing code link as a QR code ("Pair another device"; ADR 0034, pairing
// step 1): the phone scans it and opens the link, so pairing it is one scan.
// Encoded by `uqr` (shipped with the page, DS-4) and drawn here as one SVG
// path of the dark modules in `currentColor`, on the paper the stylesheet
// gives it in both themes (a scanner needs dark on light). The link rides on
// `data-qr-link` so Seam 2 can check what the drawing encodes.

import { encode } from "uqr";

/** The dark modules of `text`'s QR code as an SVG path, and its side in modules. */
export function qrPath(text: string): { d: string; size: number } {
  const { data, size } = encode(text, { ecc: "M", border: 2 });
  let d = "";
  data.forEach((row, y) => {
    row.forEach((dark, x) => {
      if (dark) d += `M${x} ${y}h1v1h-1z`;
    });
  });
  return { d, size };
}

export function QrCode({ link, label }: { link: string; label: string }) {
  const { d, size } = qrPath(link);
  return (
    <svg
      className="env-qr"
      viewBox={`0 0 ${size} ${size}`}
      role="img"
      aria-label={label}
      shapeRendering="crispEdges"
      data-qr-link={link}
      data-qr-size={size}
    >
      <path d={d} fill="currentColor" />
    </svg>
  );
}
