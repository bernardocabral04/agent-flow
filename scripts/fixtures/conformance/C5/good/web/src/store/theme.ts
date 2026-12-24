export type Theme = "dark" | "light";

export function readTheme(): Theme {
  return localStorage.getItem("agent-flow:theme") === "light" ? "light" : "dark";
}
