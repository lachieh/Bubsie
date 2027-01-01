import { execFileSync } from "node:child_process";
import { generateKeyPairSync, X509Certificate } from "node:crypto";
import { mkdtempDisposableSync, readFileSync } from "node:fs";
import { Agent } from "node:https";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { gaxios } from "google-auth-library";

import { firebase } from "./fcm.js";
import { firebaseAuth } from "./firebase-auth.js";

const workload = () => {
  using directory = mkdtempDisposableSync(join(tmpdir(), "timer-test-"));
  const key = join(directory.path, "client.key");
  const certificate = execFileSync(
    "openssl",
    [
      "req",
      "-x509",
      "-nodes",
      "-newkey",
      "ec",
      "-pkeyopt",
      "ec_paramgen_curve:prime256v1",
      "-days",
      "1",
      "-subj",
      "/CN=timer-test",
      "-addext",
      "basicConstraints=critical,CA:FALSE",
      "-keyout",
      key,
    ],
    { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }
  );
  return {
    audience:
      "//iam.googleapis.com/projects/123456789/locations/global/workloadIdentityPools/test-pool/providers/test-sender",
    certificate,
    client_email: "timer-sender@demo-bubsie.iam.gserviceaccount.com",
    private_key: readFileSync(key, "utf8"),
    project_id: "demo-bubsie",
    type: "x509",
  };
};

const reply = (data: unknown) =>
  Object.assign(new Response(), {
    config: { headers: new Headers(), url: new URL("https://example.test") },
    data,
  });

describe("google workload identity for timer delivery", () => {
  it("uses mutual TLS only at Google STS and requests a cached messaging token", async () => {
    const identity = workload();
    const { auth } = firebaseAuth(
      JSON.stringify({
        ...identity,
        token_url: "https://example.test",
        service_account_impersonation_url: "https://example.test",
      })
    );
    const request = vi
      .spyOn(gaxios.Gaxios.prototype, "request")
      .mockRejectedValue(new Error("unexpected request"))
      .mockResolvedValueOnce(
        reply({ access_token: "source", expires_in: 3600 })
      )
      .mockResolvedValueOnce(
        reply({
          accessToken: "sender",
          expireTime: new Date(Date.now() + 3_600_000).toISOString(),
        })
      );
    try {
      await expect(auth.getAccessToken()).resolves.toMatchObject({
        token: "sender",
      });
      await expect(auth.getAccessToken()).resolves.toMatchObject({
        token: "sender",
      });
      expect(request).toHaveBeenCalledTimes(2);
      const [[exchange], [issue]] = request.mock.calls;
      expect(exchange).toMatchObject({
        agent: expect.any(Agent),
        data: {
          audience: identity.audience,
          subject_token: JSON.stringify([
            new X509Certificate(identity.certificate).raw.toString("base64"),
          ]),
          subject_token_type: "urn:ietf:params:oauth:token-type:mtls",
        },
        redirect: "error",
        url: "https://sts.mtls.googleapis.com/v1/token",
      });
      expect(issue).toMatchObject({
        data: { scope: ["https://www.googleapis.com/auth/firebase.messaging"] },
        url: `https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/${identity.client_email}:generateAccessToken`,
      });
      expect(issue).not.toHaveProperty("agent");
    } finally {
      request.mockRestore();
    }
  });

  it("keeps the certificate private and rejects a different key or invalid provider", () => {
    const identity = workload();
    const apiKey = `AIza${"a".repeat(35)}`;
    const appId = "1:123456789:android:0123456789abcdef";
    const settings = {
      fcmApiKey: apiKey,
      fcmAppId: appId,
      fcmServiceAccount: JSON.stringify(identity),
    };
    expect(firebase(settings)?.project).toStrictEqual({
      apiKey,
      appId,
      projectId: identity.project_id,
      relay: false,
    });
    const other = generateKeyPairSync("ec", {
      namedCurve: "prime256v1",
    }).privateKey.export({ type: "pkcs8", format: "pem" });
    for (const change of [
      { private_key: other },
      { audience: "https://example.test" },
      { client_email: "invalid@example.test" },
    ]) {
      expect(() =>
        firebaseAuth(JSON.stringify({ ...identity, ...change }))
      ).toThrow(Error);
    }
  });
});
