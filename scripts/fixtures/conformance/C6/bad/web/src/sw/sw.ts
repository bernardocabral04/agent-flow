importScripts("/extra.js");
self.addEventListener("fetch", (event) => {
  event.respondWith(new Response("offline"));
});
self.addEventListener("push", async () => {
  await fetch("/api/ping");
  await caches.open("v1");
});
