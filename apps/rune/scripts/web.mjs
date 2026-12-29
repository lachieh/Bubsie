import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  mkdirSync,
  readFileSync,
  readdirSync,
  cpSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const app = resolve(root, "../web/public/rune");
const target = "wasm32-unknown-unknown";
const cargo = (...args) =>
  execFileSync("cargo", args, { cwd: root, stdio: "inherit" });

cargo("build", "--locked", "--profile", "web", "--lib", "--target", target);
const metadata = execFileSync(
  "cargo",
  ["metadata", "--format-version", "1", "--no-deps"],
  { cwd: root }
);
const dir = JSON.parse(metadata).target_directory;
const stage = join(dir, "rune-web");
rmSync(stage, { force: true, recursive: true });
mkdirSync(stage, { recursive: true });
execFileSync(
  "wasm-bindgen",
  [
    "--target",
    "web",
    "--no-typescript",
    "--remove-name-section",
    "--remove-producers-section",
    "--out-dir",
    stage,
    join(dir, target, "web/bubsie.wasm"),
  ],
  { cwd: root, stdio: "inherit" }
);

const files = readdirSync(stage, { recursive: true, withFileTypes: true })
  .filter((file) => file.isFile())
  .map((file) =>
    relative(stage, join(file.parentPath, file.name)).split(sep).join("/")
  )
  .toSorted();
const manifest = JSON.parse(
  readFileSync(join(app, "../manifest.json"), "utf8")
);
const routes = readFileSync(join(app, "../../src/lib/app-routes.json"), "utf8");
const assets = [
  "/rune/index.html",
  "/rune/start.js",
  "/rune/account-storage.js",
  "/manifest.json",
  "/icons/icon.svg",
  "/icons/apple-touch-icon.png",
  ...manifest.icons.map((icon) => icon.src),
  ...files.map((file) => `/rune/pkg/${file}`),
];
const template = readFileSync(join(root, "web/worker.js"), "utf8");
const hash = createHash("sha256").update(template).update(routes);
for (const path of assets) {
  const prefix = "/rune/pkg/";
  const file = path.startsWith(prefix)
    ? join(stage, path.slice(prefix.length))
    : join(app, "..", path);
  hash.update(path).update(readFileSync(file));
}
const version = hash.digest("hex").slice(0, 16);
const worker = template
  .replace('"BUILD_ID"', JSON.stringify(version))
  .replace('["ASSET_PATHS"]', JSON.stringify(assets))
  .replace('["APP_ROUTES"]', routes.trim());
rmSync(join(app, "pkg"), { force: true, recursive: true });
cpSync(stage, join(app, "pkg"), { recursive: true });
writeFileSync(join(app, "../sw.js"), worker);
