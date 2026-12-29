import { createPrivateKey, sign } from "node:crypto";
import { readFileSync } from "node:fs";
import { parseArgs } from "node:util";

const bundle = "app.bubsie.mobile";
const ready = new Set([
  "BETA_APPROVED",
  "READY_FOR_BETA_TESTING",
  "IN_BETA_TESTING",
]);
const invitation = /^https:\/\/testflight\.apple\.com\/join\/[\w-]+$/u;
const usage =
  'pnpm rune:testflight-link --version 0.1.0 --build-number 2 --group "Public beta" [--enable]';
const encode = (data) =>
  Buffer.from(JSON.stringify(data)).toString("base64url");

function appleClient() {
  const { ASC_ISSUER_ID, ASC_KEY_ID, ASC_KEY_PATH } = process.env;
  if (!(ASC_ISSUER_ID && ASC_KEY_ID && ASC_KEY_PATH))
    throw new Error(
      "Set ASC_ISSUER_ID, ASC_KEY_ID and ASC_KEY_PATH for your team key."
    );
  const key = createPrivateKey(readFileSync(ASC_KEY_PATH));
  if (key.asymmetricKeyDetails?.namedCurve !== "prime256v1")
    throw new Error("Use the P-256 team API key from App Store Connect.");
  const iat = Math.floor(Date.now() / 1000);
  const header = encode({ alg: "ES256", kid: ASC_KEY_ID, typ: "JWT" });
  const payload = encode({
    aud: "appstoreconnect-v1",
    exp: iat + 300,
    iat,
    iss: ASC_ISSUER_ID,
  });
  const message = `${header}.${payload}`;
  const signature = sign("sha256", Buffer.from(message), {
    key,
    dsaEncoding: "ieee-p1363",
  });
  const authorization = `Bearer ${message}.${signature.toString("base64url")}`;

  return async (path, params, update) => {
    const url = new URL(`https://api.appstoreconnect.apple.com/v1/${path}`);
    url.search = new URLSearchParams(params).toString();
    const response = await fetch(url, {
      method: update ? "PATCH" : "GET",
      redirect: "error",
      signal: AbortSignal.timeout(20_000),
      headers: { authorization, "Content-Type": "application/json" },
      body: update ? JSON.stringify({ data: update }) : undefined,
    });
    if (!response.ok)
      throw new Error(
        `App Store Connect returned HTTP ${response.status} for ${path}. Check team access and build status.`
      );
    return response.json();
  };
}

function only({ data, links }, description) {
  if (data?.length !== 1 || links?.next || !data[0].id)
    throw new Error(
      `Expected exactly one ${description} in App Store Connect.`
    );
  return data[0];
}

export async function testFlightLink(
  { version, build, group, enable },
  request
) {
  const app = only(
    await request("apps", { "filter[bundleId]": bundle }),
    bundle
  );
  if (app.attributes.bundleId !== bundle)
    throw new Error("Unexpected app bundle.");
  const target = only(
    await request("builds", {
      "filter[app]": app.id,
      "filter[preReleaseVersion.platform]": "IOS",
      "filter[preReleaseVersion.version]": version,
      "filter[version]": build,
    }),
    `iOS build ${version} (${build})`
  );
  const info = target.attributes;
  if (
    info.version !== build ||
    info.expired !== false ||
    info.processingState !== "VALID" ||
    info.buildAudienceType !== "APP_STORE_ELIGIBLE"
  )
    throw new Error(
      "Choose a processed, unexpired build eligible for external testing."
    );
  const { data: detail } = await request(
    `builds/${encodeURIComponent(target.id)}/buildBetaDetail`
  );
  const state = detail.attributes.externalBuildState;
  if (!ready.has(state))
    throw new Error(
      `Apple reports ${state}. Complete external beta review before sharing this build.`
    );

  const external = only(
    await request("betaGroups", {
      "filter[app]": app.id,
      "filter[builds]": target.id,
      "filter[isInternalGroup]": "false",
      "filter[name]": group,
    }),
    `external group named "${group}" containing this build`
  );
  if (
    external.attributes.isInternalGroup !== false ||
    external.attributes.name !== group
  )
    throw new Error("The external group does not match.");
  let current = external;
  if (!current.attributes.publicLinkEnabled) {
    if (!enable)
      throw new Error(
        "The public link is disabled. Use --enable to open this group to testers."
      );
    const path = `betaGroups/${encodeURIComponent(external.id)}`;
    await request(
      path,
      {},
      {
        id: external.id,
        type: "betaGroups",
        attributes: { publicLinkEnabled: true },
      }
    );
    const updated = await request(path);
    current = updated.data;
  }
  const { publicLink, publicLinkEnabled } = current.attributes;
  if (
    current.id !== external.id ||
    !publicLinkEnabled ||
    !invitation.test(publicLink)
  )
    throw new Error(
      "Apple has not returned a public TestFlight link for this group. Check again after processing."
    );
  return publicLink;
}

async function main() {
  const { values } = parseArgs({
    options: {
      version: { type: "string" },
      "build-number": { type: "string" },
      group: { type: "string" },
      enable: { type: "boolean" },
      help: { type: "boolean" },
    },
  });
  if (values.help) {
    process.stdout.write(
      `${usage}\nRead-only unless --enable is supplied. Uses an App Store Connect team key.\n`
    );
    return;
  }
  const { version, group, enable, "build-number": build } = values;
  if (!version || !build || !group?.trim()) throw new Error(usage);
  const link = await testFlightLink(
    { version, build, group, enable },
    appleClient()
  );
  process.stdout.write(`${link}\n`);
}

if (import.meta.main) {
  try {
    await main();
  } catch (error) {
    process.stderr.write(`${error.message}\n`);
    process.exitCode = 1;
  }
}
