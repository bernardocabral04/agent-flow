// The page's entry: the tokens and the base styles, then the app. The theme is
// already on <html>: index.html runs store/theme.ts first, as /theme.js. The
// import here applies it again, to the same result (and applies it under
// `vite dev`, which serves no /theme.js).
import "./styles/tokens.css";
import "./styles/global.css";
import "./store/theme";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";

const root = document.getElementById("root");
if (root !== null) {
  createRoot(root).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}
