import assert from "node:assert/strict";
import { test } from "node:test";

import { testFlightLink } from "./testflight.mjs";

const target = { version: "0.1.0", build: "7", group: "Test group" };
const link = "https://testflight.apple.com/join/TESTONLY";

function fixture() {
  const build = {
    id: "build",
    attributes: {
      version: target.build,
      expired: false,
      processingState: "VALID",
      buildAudienceType: "APP_STORE_ELIGIBLE",
    },
  };
  const review = { attributes: { externalBuildState: "IN_BETA_TESTING" } };
  const group = {
    id: "external",
    attributes: {
      name: target.group,
      isInternalGroup: false,
      publicLink: link,
      publicLinkEnabled: true,
    },
  };
  const responses = {
    apps: {
      data: [{ id: "app", attributes: { bundleId: "app.bubsie.mobile" } }],
    },
    builds: { data: [build] },
    "builds/build/buildBetaDetail": { data: review },
    betaGroups: { data: [group] },
    "betaGroups/external": { data: group },
  };
  const updates = [];
  const filters = {};
  const request = (path, params, update) => {
    if (update) {
      updates.push({ path, update });
      Object.assign(group.attributes, update.attributes);
    } else {
      filters[path] = params;
    }
    return Promise.resolve(structuredClone(responses[path]));
  };
  return { build, group, filters, review, responses, request, updates };
}

test("selects the precise iOS build and reads an existing link without changes", async () => {
  const { filters, request, updates } = fixture();
  assert.equal(await testFlightLink(target, request), link);
  assert.deepEqual(filters.apps, { "filter[bundleId]": "app.bubsie.mobile" });
  assert.deepEqual(filters.builds, {
    "filter[app]": "app",
    "filter[preReleaseVersion.platform]": "IOS",
    "filter[preReleaseVersion.version]": target.version,
    "filter[version]": target.build,
  });
  assert.deepEqual(filters.betaGroups, {
    "filter[app]": "app",
    "filter[builds]": "build",
    "filter[isInternalGroup]": "false",
    "filter[name]": target.group,
  });
  assert.deepEqual(updates, []);
});

test("enabling an invitation requires opt-in and preserves the group’s tester limit", async () => {
  const { group, request, updates } = fixture();
  group.attributes.publicLinkEnabled = false;
  await assert.rejects(testFlightLink(target, request), /disabled/u);
  assert.deepEqual(updates, []);
  const enable = { ...target, enable: true };
  assert.equal(await testFlightLink(enable, request), link);
  assert.equal(await testFlightLink(enable, request), link);
  assert.deepEqual(updates, [
    {
      path: "betaGroups/external",
      update: {
        type: "betaGroups",
        id: "external",
        attributes: { publicLinkEnabled: true },
      },
    },
  ]);
});

test("pending review, expired builds, internal groups and ambiguous matches never publish", async () => {
  for (const alter of [
    ({ review }) => {
      review.attributes.externalBuildState = "IN_BETA_REVIEW";
    },
    ({ build }) => {
      build.attributes.expired = true;
    },
    ({ build }) => {
      build.attributes.buildAudienceType = "INTERNAL_ONLY";
    },
    ({ group }) => {
      group.attributes.isInternalGroup = true;
    },
    ({ group }) => {
      group.attributes.name = "Different group";
    },
    ({ responses }) => {
      responses.builds.data = [];
    },
    ({ responses }) => {
      responses.betaGroups.links = { next: "more" };
    },
  ]) {
    const sample = fixture();
    sample.group.attributes.publicLinkEnabled = false;
    alter(sample);
    await assert.rejects(
      testFlightLink({ ...target, enable: true }, sample.request)
    );
    assert.deepEqual(sample.updates, []);
  }
});

test("never constructs an invitation from an ID or accepts an unrelated URL", async () => {
  for (const value of [null, "https://example.test/join/TESTONLY"]) {
    const { group, request } = fixture();
    group.attributes.publicLink = value;
    await assert.rejects(testFlightLink(target, request), /not returned/u);
  }
});
