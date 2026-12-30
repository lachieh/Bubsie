import assert from "node:assert/strict";
import { test } from "node:test";

import { promote, publish, readListing, updateListing } from "./play.mjs";

const target = { bundle: Buffer.from("aab"), build: "384", version: "0.9.0" };

// Answers like Play: changes land only when an edit is committed.
function play({ tracks = {}, bundles = [], draftApp = false } = {}) {
  const store = { tracks, bundles, uploads: 0 };
  const edit = structuredClone(tracks);
  const answer = (method, resource, body) => {
    if (resource === "") return { id: "1" };
    if (resource === "/1:commit") {
      const open = Object.values(edit).flat();
      if (draftApp && open.some(({ status }) => status !== "draft"))
        throw new Error(
          "Only releases with status draft may be created on draft app."
        );
      store.tracks = structuredClone(edit);
      return {};
    }
    if (resource === "/1/bundles") {
      if (method === "GET") return { bundles: store.bundles };
      store.uploads += 1;
      return { versionCode: 384 };
    }
    const track = resource.replace("/1/tracks/", "");
    if (method === "PUT") edit[track] = body.releases;
    return { track, releases: edit[track] };
  };
  const request = async (...call) => await answer(...call);
  return { request, store };
}

const size = (png) => [png.readUInt32BE(16), png.readUInt32BE(20)];
const live = (code) => ({
  name: `v${code}`,
  status: "completed",
  versionCodes: [code],
});

test("publishes a new build to internal testers", async () => {
  const { request, store } = play({ tracks: { internal: [live("380")] } });
  await publish(target, request);
  assert.equal(store.uploads, 1);
  assert.deepEqual(store.tracks.internal, [
    { name: "0.9.0 (384)", status: "completed", versionCodes: ["384"] },
  ]);
});

test("a repeated publish changes nothing", async () => {
  const { request, store } = play({ tracks: { internal: [live("384")] } });
  assert.match(await publish(target, request), /already/u);
  assert.equal(store.uploads, 0);
  assert.deepEqual(store.tracks.internal, [live("384")]);
});

test("reuses a bundle Play already has", async () => {
  const { request, store } = play({ bundles: [{ versionCode: 384 }] });
  await publish(target, request);
  assert.equal(store.uploads, 0);
  assert.deepEqual(store.tracks.internal[0].versionCodes, ["384"]);
});

test("rejects a bundle with another build number", async () => {
  const { request, store } = play();
  await assert.rejects(publish({ ...target, build: "385" }, request), /384/u);
  assert.deepEqual(store.tracks, {});
});

test("saves a draft while the app itself is a draft", async () => {
  const { request, store } = play({ draftApp: true });
  assert.match(await publish(target, request), /draft/u);
  assert.equal(store.tracks.internal[0].status, "draft");
});

test("promotes the tested build to everyone with its notes", async () => {
  const { request, store } = play({
    tracks: { internal: [live("384")], production: [live("380")] },
  });
  await promote({ percent: 100, notes: "Calmer timers" }, request);
  assert.deepEqual(store.tracks.production, [
    {
      ...live("384"),
      releaseNotes: [{ language: "en-US", text: "Calmer timers" }],
    },
  ]);
});

test("a staged rollout keeps the current release for everyone else", async () => {
  const { request, store } = play({
    tracks: { internal: [live("384")], production: [live("380")] },
  });
  await promote({ percent: 20 }, request);
  assert.deepEqual(store.tracks.production, [
    { ...live("384"), status: "inProgress", userFraction: 0.2 },
    live("380"),
  ]);
});

test("refuses to promote drafts, bad percentages or a staged first release", async () => {
  const draft = play({
    tracks: { internal: [{ ...live("384"), status: "draft" }] },
  });
  await assert.rejects(
    promote({ percent: 100 }, draft.request),
    /no released/u
  );
  const first = play({ tracks: { internal: [live("384")] } });
  for (const percent of [0, 101, Number.NaN])
    await assert.rejects(promote({ percent }, first.request), /percentage/u);
  await assert.rejects(promote({ percent: 20 }, first.request), /100%/u);
  assert.equal(first.store.tracks.production, undefined);
});

test("the listing in the repository fits Play's rules", () => {
  const { images, text } = readListing("en-US");
  assert.match(text.fullDescription, /not a medical device/u);
  assert.match(text.fullDescription, /\n- Log care offline\. It syncs/u);
  assert.match(text.fullDescription, /finish it on another\.\n/u);
  assert.deepEqual(size(images.icon[0]), [512, 512]);
  assert.deepEqual(size(images.featureGraphic[0]), [1024, 500]);
  const opaque = 2;
  for (const set of ["phone", "sevenInch", "tenInch"]) {
    const shots = images[`${set}Screenshots`];
    assert.ok(shots.length >= 4 && shots.length <= 8);
    for (const shot of shots) {
      const [width, height] = size(shot);
      assert.ok(width >= 1080 && height * 9 === width * 16);
      assert.equal(shot[25], opaque);
    }
  }
});

test("a listing update replaces each image set in order, then commits", async () => {
  const calls = [];
  const request = async (method, resource, body) => {
    await calls.push([method, resource, body]);
    return { id: "1" };
  };
  const [first, second] = [Buffer.from("1"), Buffer.from("2")];
  const listing = {
    images: { phoneScreenshots: [first, second] },
    language: "en-US",
    text: { title: "Bubsie" },
  };
  await updateListing(listing, request);
  const shots = "/1/listings/en-US/phoneScreenshots";
  assert.deepEqual(calls, [
    ["POST", "", undefined],
    ["PUT", "/1/listings/en-US", { language: "en-US", title: "Bubsie" }],
    ["DELETE", shots, undefined],
    ["POST", shots, first],
    ["POST", shots, second],
    ["POST", "/1:commit", undefined],
  ]);
});
