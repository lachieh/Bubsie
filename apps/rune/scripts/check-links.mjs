import { isDeepStrictEqual } from "node:util";

const bundle = "app.bubsie.mobile";
const team = /^[A-Z0-9]{10}$/u;
const fingerprint = /^(?:[A-F\d]{2}:){31}[A-F\d]{2}$/iu;

async function association(origin, path, read) {
  const url = new URL(`/.well-known/${path}`, origin);
  const response = await read(url, {
    redirect: "manual",
    signal: AbortSignal.timeout(15_000),
  });
  if (response.status !== 200)
    throw new Error(
      `${url} returned HTTP ${response.status}. Serve it directly without redirects.`
    );
  const type = response.headers
    .get("content-type")
    ?.split(";")[0]
    .trim()
    .toLowerCase();
  if (type !== "application/json")
    throw new Error(`${url} must serve application/json.`);
  return response.json();
}

async function checkApple({ origin, teamId }, read) {
  const file = await association(origin, "apple-app-site-association", read);
  if (!file?.applinks?.details?.length)
    throw new Error("No app registered. Configure BUBSIE_WEB_APPLE_TEAM_ID.");
  if (!team.test(teamId ?? ""))
    throw new Error(
      "Set BUBSIE_WEB_APPLE_TEAM_ID to the expected signing team."
    );
  const id = `${teamId}.${bundle}`;
  const { details } = file.applinks;
  const [app] = details;
  if (
    details.length !== 1 ||
    !isDeepStrictEqual(app?.appIDs, [id]) ||
    !isDeepStrictEqual(file.webcredentials?.apps, [id])
  )
    throw new Error(`Expected ${id} for links and passkeys.`);
  // Bubsie publishes exact paths. A wildcard can also claim browser emails.
  const paths = app.components?.map((rule) => rule["/"]);
  if (
    !paths?.includes("/auth/verify") ||
    paths.includes("/auth/verify/web") ||
    app.components.some(
      (rule) => Object.keys(rule).length !== 1 || /[*?]/u.test(rule["/"])
    )
  )
    throw new Error(
      "Check the app-only /auth/verify path and leave /auth/verify/web to browsers."
    );
}

async function checkAndroid({ origin, certificate }, read) {
  const file = await association(origin, "assetlinks.json", read);
  if (!file?.length)
    throw new Error(
      "No app registered. Configure BUBSIE_WEB_ANDROID_CERTIFICATE_SHA256."
    );
  const expected = certificate
    ?.split(",")
    .map((value) => value.trim().toUpperCase());
  if (!expected?.every((value) => fingerprint.test(value)))
    throw new Error(
      "Set BUBSIE_WEB_ANDROID_CERTIFICATE_SHA256 to the Play app signing fingerprints."
    );
  const [entry] = file;
  const target = entry?.target;
  const certificates = target?.sha256_cert_fingerprints;
  if (
    file.length !== 1 ||
    target?.namespace !== "android_app" ||
    target.package_name !== bundle ||
    !Array.isArray(certificates) ||
    !isDeepStrictEqual(certificates.toSorted(), expected.toSorted()) ||
    !Array.isArray(entry.relation) ||
    !entry.relation.includes("delegate_permission/common.handle_all_urls") ||
    !entry.relation.includes("delegate_permission/common.get_login_creds")
  )
    throw new Error(
      `Expected ${bundle} and its Play signing certificate for links and passkeys.`
    );
}

export async function checkLinks(options, read = fetch) {
  const url = new URL(options.origin);
  if (url.protocol !== "https:" || url.href !== `${url.origin}/`)
    throw new Error("Use the HTTPS web origin without a path or credentials.");
  const results = await Promise.allSettled([
    checkApple(options, read),
    checkAndroid(options, read),
  ]);
  const issues = results.flatMap((result, index) =>
    result.status === "rejected"
      ? [`${index === 0 ? "Apple" : "Android"} — ${result.reason.message}`]
      : []
  );
  if (issues.length) throw new Error(issues.join("\n"));
}

if (import.meta.main) {
  const origin = process.env.BUBSIE_MOBILE_WEB_URL ?? "https://bubsie.app";
  try {
    await checkLinks({
      origin,
      teamId: process.env.BUBSIE_WEB_APPLE_TEAM_ID,
      certificate: process.env.BUBSIE_WEB_ANDROID_CERTIFICATE_SHA256,
    });
    process.stdout.write(
      `Apple and Android associations match the release identities at ${origin}.\n`
    );
  } catch (error) {
    process.stderr.write(`${error.message}\n`);
    process.exitCode = 1;
  }
}
