import assert from "node:assert/strict";
import { test } from "node:test";

import { checkLinks } from "./check-links.mjs";

const teamId = "TESTTEAM01";
const certificate = Array.from({ length: 32 }, () => "ab").join(":");
const expected = { teamId, certificate, origin: "https://family.example" };

function fixture() {
  const appIDs = [`${teamId}.app.bubsie.mobile`];
  const components = [{ "/": "/auth/verify" }];
  const apple = {
    applinks: { details: [{ appIDs, components }] },
    webcredentials: { apps: appIDs },
  };
  const android = [
    {
      relation: [
        "delegate_permission/common.handle_all_urls",
        "delegate_permission/common.get_login_creds",
      ],
      target: {
        namespace: "android_app",
        package_name: "app.bubsie.mobile",
        sha256_cert_fingerprints: [certificate.toUpperCase()],
      },
    },
  ];
  const read = (url, options) => {
    assert.equal(options.redirect, "manual");
    assert.equal(url.origin, expected.origin);
    if (url.pathname === "/.well-known/apple-app-site-association")
      return Response.json(apple);
    assert.equal(url.pathname, "/.well-known/assetlinks.json");
    return Response.json(android);
  };
  return { apple, android, components, read };
}

test("checks each public file against the release identities", async () => {
  const { read } = fixture();
  await checkLinks(expected, read);
  await assert.rejects(
    checkLinks({ ...expected, teamId: "WRONG12345" }, read),
    /Apple/u
  );
  await assert.rejects(
    checkLinks(
      { ...expected, certificate: certificate.replace("ab", "ff") },
      read
    ),
    /Android/u
  );
});

test("reports both unconfigured associations in one run", async () => {
  const { read, apple, android } = fixture();
  apple.applinks.details = [];
  apple.webcredentials.apps = [];
  android.length = 0;
  await assert.rejects(checkLinks(expected, read), /Apple[\s\S]+Android/u);
});

test("requires exactly the Play certificates in use, in any order", async () => {
  const { read, android } = fixture();
  const other = certificate.replace("ab", "fe");
  const multiple = { ...expected, certificate: `${other}, ${certificate}` };
  await assert.rejects(checkLinks(multiple, read), /Android/u);
  android[0].target.sha256_cert_fingerprints.push(other.toUpperCase());
  await checkLinks(multiple, read);
  await assert.rejects(checkLinks(expected, read), /Android/u);
});

test("keeps browser email links out of native routing", async () => {
  const { read, components } = fixture();
  components.push({ "/": "/auth/verify/web" });
  await assert.rejects(checkLinks(expected, read), /Apple/u);
  components.pop();
  components[0]["/"] = "/auth/*";
  await assert.rejects(checkLinks(expected, read), /Apple/u);
});

test("refuses insecure origins, redirects and non-JSON responses", async () => {
  await assert.rejects(
    checkLinks(
      { ...expected, origin: "http://family.example" },
      fixture().read
    ),
    /HTTPS/u
  );
  await assert.rejects(
    checkLinks(expected, () => Response.redirect(expected.origin)),
    /HTTP 302/u
  );
  await assert.rejects(
    checkLinks(expected, () => new Response("<html>")),
    /application\/json/u
  );
});
