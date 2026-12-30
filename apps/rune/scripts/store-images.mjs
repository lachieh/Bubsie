// Renders Google Play's screenshots from the app's own sample scenes.
// Usage: pnpm rune:store-images
import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";

const app = path.resolve(import.meta.dirname, "..");
const fromWeb = createRequire(path.resolve(app, "../web/package.json"));
const sharp = createRequire(fromWeb.resolve("next/package.json"))("sharp");
const images = path.join(app, "android/play/en-US/images");
const shots = [
  ["1-today", "today"],
  ["2-nap", "today-nap"],
  ["3-week", "week"],
  // A slightly larger phone scale ends the page above the next heading.
  ["4-growth", "growth", { phoneScreenshots: ["3.125", "432x768"] }],
  ["5-station", "station"],
];
// Play promotes apps whose portrait screenshots are 9:16 and at least 1080 px.
const devices = [
  { folder: "phoneScreenshots", scale: "3", size: "450x800" },
  { folder: "sevenInchScreenshots", scale: "2.5", size: "576x1024" },
  { folder: "tenInchScreenshots", scale: "2", size: "810x1440" },
];

function cargo(args) {
  const { status, stderr } = spawnSync(
    "cargo",
    ["run", "--quiet", "--locked", "--features", "scenes", "--", ...args],
    {
      cwd: app,
      stdio: ["ignore", "inherit", "pipe"],
      env: { ...process.env, TZ: "UTC" },
    }
  );
  if (status !== 0)
    throw new Error(`Could not render ${args.join(" ")}\n${stderr}`);
}

for (const { folder, scale, size } of devices) {
  const target = path.join(images, folder);
  rmSync(target, { force: true, recursive: true });
  mkdirSync(target, { recursive: true });
  for (const [name, scene, fit = {}] of shots) {
    const [zoom, view] = fit[folder] ?? [scale, size];
    const file = path.join(target, `${name}.png`);
    cargo([
      ...`--scene ${scene} --size ${view} --scale ${zoom} --settle --snap`.split(
        " "
      ),
      file,
    ]);
    // Play rejects screenshots with an alpha channel.
    const flat = await sharp(readFileSync(file)).removeAlpha().png().toBuffer();
    writeFileSync(file, flat);
  }
}
