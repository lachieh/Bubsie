const version = "BUILD_ID";
const assets = ["ASSET_PATHS"];
const prefix = "bubsie-rune-";
const name = prefix + version;

self.addEventListener("install", (event) => {
  event.waitUntil(
    (async () => {
      const cache = await caches.open(name);
      // Revalidate the shell for this version. A matching ETag lets the
      // browser reuse the Wasm it just downloaded for the first launch.
      await cache.addAll(
        assets.map((path) => new Request(path, { cache: "no-cache" }))
      );
      await self.skipWaiting();
    })()
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      for (const key of await caches.keys()) {
        if (key.startsWith(prefix) && key !== name) await caches.delete(key);
      }
      await self.clients.claim();
    })()
  );
});

// A single version of the shell, bindings and Wasm module must load together.
// Sign-in URLs and API responses are never stored by the worker.
self.addEventListener("fetch", (event) => {
  if (event.request.method !== "GET") return;
  const url = new URL(event.request.url);
  if (url.origin !== location.origin) return;
  const path = url.pathname === "/rune" ? "/rune/index.html" : url.pathname;
  if (!assets.includes(path)) return;
  event.respondWith(
    (async () => {
      const cache = await caches.open(name);
      return (await cache.match(path)) ?? fetch(event.request);
    })()
  );
});
