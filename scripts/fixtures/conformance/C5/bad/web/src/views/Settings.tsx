export function Settings() {
  localStorage.setItem("theme", "dark");
  indexedDB.deleteDatabase("agent-flow");
  caches.delete("v1");
  return <p>{sessionStorage.getItem("x")}</p>;
}
