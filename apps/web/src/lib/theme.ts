/**
 * Decides light or dark for this moment and makes the page and the phone's
 * system bars agree: toggles `.dark` on <html> from 8pm to 7am and sets the
 * one theme-color meta to the surface colour the page actually paints, which
 * is also dark whenever the phone is in dark mode (globals.css
 * `prefers-color-scheme: dark`).
 *
 * Runs before first paint as an inline <head> script via `.toString()`, so it
 * must not reference anything outside its own body.
 */
export function applyTheme(now: Date = new Date()): void {
  const LIGHT_SURFACE = "#f8f1e7";
  const DARK_SURFACE = "#0e0b05";
  const html = document.documentElement;
  const hour = now.getHours();
  const scheduledDark = hour >= 20 || hour < 7;
  html.classList.toggle("dark", scheduledDark);

  const paintsDark =
    scheduledDark || matchMedia("(prefers-color-scheme: dark)").matches;
  let meta = document.querySelector<HTMLMetaElement>(
    'meta[name="theme-color"]'
  );
  if (!meta) {
    meta = document.createElement("meta");
    meta.name = "theme-color";
    document.head.append(meta);
  }
  meta.content = paintsDark ? DARK_SURFACE : LIGHT_SURFACE;
}

export const applyThemeScript = `(${applyTheme.toString()})()`;
