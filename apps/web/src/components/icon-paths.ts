import iconPaths from "./icon-paths.json";

export const ICON_STROKE = 1.75;

export const ICON_PATHS = iconPaths;

export type IconName = keyof typeof ICON_PATHS;

const p = (n: number) => Number(n.toFixed(2));

export const pebblePath = (x: number, y: number, s: number) =>
  [
    `M${p(x + 0.4 * s)} ${p(y)}`,
    `A${p(0.6 * s)} ${p(0.55 * s)} 0 0 1 ${p(x + s)} ${p(y + 0.55 * s)}`,
    `A${p(0.45 * s)} ${p(0.45 * s)} 0 0 1 ${p(x + 0.55 * s)} ${p(y + s)}`,
    `A${p(0.55 * s)} ${p(0.45 * s)} 0 0 1 ${p(x)} ${p(y + 0.55 * s)}`,
    `A${p(0.4 * s)} ${p(0.55 * s)} 0 0 1 ${p(x + 0.4 * s)} ${p(y)}Z`,
  ].join("");
