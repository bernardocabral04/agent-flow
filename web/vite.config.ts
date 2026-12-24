// The page builds into web/dist as a static site (ADR 0034): index.html, its
// hashed assets, the files of web/public (fonts, icons, favicon) and the service
// worker at /sw.js (SW-1). Base "/": every route (/, /e/…) loads /assets/…
// absolutely. No inline script or style is emitted, and nothing is loaded from
// another origin (DS-4).
import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));

export default defineConfig({
  root: here("."),
  base: "/",
  plugins: [react()],
  build: {
    outDir: here("dist"),
    emptyOutDir: true,
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    rolldownOptions: {
      // The worker is its own entry, emitted unhashed at the root so its URL and
      // scope stay stable across Releases.
      // The theme (BST-1) is its own entry too: `store/theme.ts`, emitted as a
      // classic, unhashed `/theme.js` that index.html runs synchronously in its
      // head, so the stored theme is on <html> before the first paint. Its
      // `?classic` id makes it a copy of its own, never a chunk the page's
      // bundle shares (which would give it an `export`); its entry keeps no
      // exports, and it is wrapped so its names stay out of the page's globals.
      input: {
        index: here("index.html"),
        sw: here("src/sw/sw.ts"),
        theme: `${here("src/store/theme.ts")}?classic`,
      },
      preserveEntrySignatures: false,
      output: {
        entryFileNames: (chunk) =>
          chunk.name === "sw" || chunk.name === "theme"
            ? `${chunk.name}.js`
            : "assets/[name]-[hash].js",
        banner: (chunk) => (chunk.name === "theme" ? "(()=>{" : ""),
        footer: (chunk) => (chunk.name === "theme" ? "})();" : ""),
      },
    },
  },
});
