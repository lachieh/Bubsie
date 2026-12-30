import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";

const app = "app.bubsie.mobile";
const host = "https://androidpublisher.googleapis.com";
const edits = `androidpublisher/v3/applications/${app}/edits`;
const usage = `node scripts/play.mjs publish --bundle Bubsie-release.aab --build-number 384 --version 0.9.0
node scripts/play.mjs promote --percent 100 [--notes "What changed"]
node scripts/play.mjs listing`;
const listings = path.resolve(import.meta.dirname, "../android/play");
const limits = { title: 30, shortDescription: 80, fullDescription: 4000 };

async function read(response, action) {
  const body = await response.json().catch(() => ({}));
  if (response.ok) return body;
  const reason = body.error?.message ?? "no explanation";
  throw new Error(
    `Google Play returned HTTP ${response.status} for ${action}: ${reason}`
  );
}

function contentType(resource, upload) {
  if (!upload) return "application/json";
  return resource.includes("/listings/")
    ? "image/png"
    : "application/octet-stream";
}

function playClient() {
  const token = process.env.GOOGLE_PLAY_TOKEN;
  if (!token)
    throw new Error("Set GOOGLE_PLAY_TOKEN to an androidpublisher token.");

  return async (method, resource, body) => {
    const upload = Buffer.isBuffer(body);
    const url = `${host}/${upload ? "upload/" : ""}${edits}${resource}${upload ? "?uploadType=media" : ""}`;
    const options = {
      method,
      signal: AbortSignal.timeout(upload ? 300_000 : 60_000),
      headers: {
        authorization: `Bearer ${token}`,
        "Content-Type": contentType(resource, upload),
      },
    };
    if (body) options.body = upload ? body : JSON.stringify(body);
    return read(await fetch(url, options), `${method} ${resource || "/"}`);
  };
}

async function save(request, edit, track, releases) {
  await request("PUT", `/${edit}/tracks/${track}`, { track, releases });
  await request("POST", `/${edit}:commit`);
}

export async function publish({ bundle, build, version }, request) {
  const { id: edit } = await request("POST", "");
  const { releases = [] } = await request("GET", `/${edit}/tracks/internal`);
  if (releases.some(({ versionCodes }) => versionCodes?.includes(build)))
    return `Build ${build} is already on the internal track.`;
  const { bundles = [] } = await request("GET", `/${edit}/bundles`);
  if (!bundles.some(({ versionCode }) => String(versionCode) === build)) {
    const uploaded = await request("POST", `/${edit}/bundles`, bundle);
    if (String(uploaded.versionCode) !== build)
      throw new Error(
        `The bundle is build ${uploaded.versionCode}, not ${build}.`
      );
  }
  const details = { name: `${version} (${build})`, versionCodes: [build] };
  try {
    await save(request, edit, "internal", [
      { ...details, status: "completed" },
    ]);
  } catch (error) {
    // Until the app's first release is approved, Play accepts only drafts.
    if (!/draft app/iu.test(error.message)) throw error;
    await save(request, edit, "internal", [{ ...details, status: "draft" }]);
    return `Build ${build} is a draft on the internal track. Roll it out in Play Console.`;
  }
  return `Build ${build} is live on the internal track.`;
}

export async function promote({ percent, notes }, request) {
  if (!(percent > 0 && percent <= 100))
    throw new Error("Choose a percentage above 0 and up to 100.");
  const { id: edit } = await request("POST", "");
  const internal = await request("GET", `/${edit}/tracks/internal`);
  const tested = internal.releases?.find(
    ({ status }) => status === "completed"
  );
  if (!tested?.versionCodes?.length)
    throw new Error("The internal track has no released build to promote.");
  const next = {
    name: tested.name,
    versionCodes: tested.versionCodes,
    status: "completed",
  };
  if (notes) next.releaseNotes = [{ language: "en-US", text: notes }];
  const releases = [next];
  if (percent < 100) {
    next.status = "inProgress";
    next.userFraction = percent / 100;
    // Everyone outside the rollout stays on the current release.
    const live = await request("GET", `/${edit}/tracks/production`);
    const current = live.releases?.find(({ status }) => status === "completed");
    if (!current)
      throw new Error("The first production release must go to 100%.");
    releases.push(current);
  }
  await save(request, edit, "production", releases);
  return `${tested.name} was sent to production for ${percent}% of people.`;
}

// Single images are files. Screenshot sets are folders, shown in name order.
export function readListing(language, root = listings) {
  const folder = path.join(root, language);
  const text = {};
  for (const [field, limit] of Object.entries(limits)) {
    text[field] = readFileSync(path.join(folder, `${field}.txt`), "utf8")
      .replaceAll(/(?<=\S)\n(?=[^\s-])/gu, " ")
      .trim();
    if (!text[field] || text[field].length > limit)
      throw new Error(`${field} needs 1 to ${limit} characters.`);
  }
  const images = {};
  const entries = readdirSync(path.join(folder, "images"), {
    withFileTypes: true,
  });
  for (const entry of entries) {
    const source = path.join(folder, "images", entry.name);
    if (entry.isDirectory())
      images[entry.name] = readdirSync(source)
        .filter((name) => name.endsWith(".png"))
        .toSorted()
        .map((name) => readFileSync(path.join(source, name)));
    else if (entry.name.endsWith(".png"))
      images[path.basename(entry.name, ".png")] = [readFileSync(source)];
  }
  return { images, language, text };
}

export async function updateListing({ images, language, text }, request) {
  const { id: edit } = await request("POST", "");
  const listing = `/${edit}/listings/${language}`;
  await request("PUT", listing, { language, ...text });
  for (const [type, files] of Object.entries(images)) {
    await request("DELETE", `${listing}/${type}`);
    // Play shows images in upload order.
    for (const file of files) await request("POST", `${listing}/${type}`, file);
  }
  await request("POST", `/${edit}:commit`);
  return `The ${language} store listing was updated.`;
}

async function main() {
  const { positionals, values } = parseArgs({
    allowPositionals: true,
    options: {
      bundle: { type: "string" },
      "build-number": { type: "string" },
      version: { type: "string" },
      percent: { type: "string" },
      notes: { type: "string" },
    },
  });
  const { bundle, version, percent, notes, "build-number": build } = values;
  const [command] = positionals;
  let result;
  if (command === "publish" && bundle && build && version)
    result = await publish(
      { bundle: readFileSync(bundle), build, version },
      playClient()
    );
  else if (command === "promote" && percent)
    result = await promote({ percent: Number(percent), notes }, playClient());
  else if (command === "listing")
    result = await updateListing(readListing("en-US"), playClient());
  else throw new Error(usage);
  process.stdout.write(`${result}\n`);
}

if (import.meta.main) {
  try {
    await main();
  } catch (error) {
    process.stderr.write(`${error.message}\n`);
    process.exitCode = 1;
  }
}
