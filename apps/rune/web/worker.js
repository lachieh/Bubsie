const version = "BUILD_ID";
const assets = ["ASSET_PATHS"];
const routes = new Set(["APP_ROUTES"]);
const prefix = "bubsie-rune-";
const name = prefix + version;

self.addEventListener("install", (event) => {
  event.waitUntil(
    (async () => {
      const cache = await caches.open(name);
      // A second navigation can stream Wasm while this worker installs.
      // Chromium aborts that stream when both write the same HTTP cache
      // entry. Store the install copy directly in the versioned Cache API.
      await cache.addAll(
        assets.map(
          (path) =>
            new Request(path, {
              cache: path.endsWith(".wasm") ? "no-store" : "no-cache",
            })
        )
      );
      await self.skipWaiting();
    })()
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      for (const key of await caches.keys()) {
        // The web app that Rune replaced used bubsie-v1 to bubsie-v3.
        const old = key.startsWith(prefix) || key.startsWith("bubsie-v");
        if (old && key !== name) await caches.delete(key);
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
  const opening = event.request.mode === "navigate" && routes.has(url.pathname);
  const path = opening ? "/rune/index.html" : url.pathname;
  if (!assets.includes(path)) return;
  event.respondWith(
    (async () => {
      const cache = await caches.open(name);
      return (await cache.match(path)) ?? fetch(event.request);
    })()
  );
});
