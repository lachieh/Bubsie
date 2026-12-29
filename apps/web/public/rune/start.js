const boot = document.querySelector("#boot");

function failed() {
  document.querySelector("#message").textContent =
    "Bubsie couldn’t start. Check your connection and reload.";
  boot.querySelector("a").hidden = false;
}

try {
  // Start both downloads together. Passing the response straight to the
  // bindings keeps streaming compilation and avoids a second WebKit fetch.
  const [{ default: start }, wasm] = await Promise.all([
    import("/rune/pkg/bubsie.js"),
    fetch("/rune/pkg/bubsie_bg.wasm"),
  ]);
  await start({ module_or_path: wasm });
  boot.remove();
  if ("serviceWorker" in navigator) {
    try {
      await navigator.serviceWorker.register("/rune-sw.js", {
        scope: "/rune",
        updateViaCache: "none",
      });
    } catch {
      // The app still runs online if offline caching is unavailable.
    }
  }
} catch {
  failed();
}
