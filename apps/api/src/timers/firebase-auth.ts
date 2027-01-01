import { createPrivateKey, X509Certificate } from "node:crypto";
import { Agent } from "node:https";

import { gaxios, Impersonated, JWT, OAuth2Client } from "google-auth-library";
import { z } from "zod";

const scopes = ["https://www.googleapis.com/auth/firebase.messaging"];
export const firebaseProjectId = z
  .string()
  .regex(/^[a-z][a-z0-9-]{4,28}[a-z0-9]$/u);
const account = z.object({
  client_email: z.email(),
  private_key: z.string(),
  project_id: firebaseProjectId,
  type: z.literal("service_account"),
});
const workload = account.extend({
  audience: z
    .string()
    .regex(
      /^\/\/iam\.googleapis\.com\/projects\/\d+\/locations\/global\/workloadIdentityPools\/[a-z0-9-]+\/providers\/[a-z0-9-]+$/u
    ),
  certificate: z.string(),
  client_email: z
    .string()
    .regex(/^[a-z][a-z0-9-]+@[a-z0-9-]+\.iam\.gserviceaccount\.com$/u),
  type: z.literal("x509"),
});
const credentials = z.discriminatedUnion("type", [account, workload]);
const response = z.object({
  access_token: z.string().min(1),
  expires_in: z.number().positive(),
});

// Google's file-based certificate source expects mounted files. Keep the
// runtime secret in memory and present the certificate only to Google STS.
const federated = (identity: z.infer<typeof workload>) => {
  const {
    certificate,
    private_key: key,
    client_email: targetPrincipal,
  } = identity;
  const leaf = new X509Certificate(certificate);
  if (
    !leaf.checkPrivateKey(createPrivateKey(key)) ||
    leaf.ca ||
    leaf.validFromDate.getTime() > Date.now() ||
    leaf.validToDate.getTime() <= Date.now()
  )
    throw new Error("Invalid workload certificate");
  const sourceClient = new OAuth2Client();
  const agent = new Agent({ cert: certificate, key });
  sourceClient.refreshHandler = async () => {
    const result = await gaxios.request<unknown>({
      agent,
      data: {
        audience: identity.audience,
        grant_type: "urn:ietf:params:oauth:grant-type:token-exchange",
        requested_token_type: "urn:ietf:params:oauth:token-type:access_token",
        scope: "https://www.googleapis.com/auth/iam",
        subject_token: JSON.stringify([leaf.raw.toString("base64")]),
        subject_token_type: "urn:ietf:params:oauth:token-type:mtls",
      },
      method: "POST",
      redirect: "error",
      timeout: 10_000,
      url: "https://sts.mtls.googleapis.com/v1/token",
    });
    const token = response.parse(result.data);
    return {
      access_token: token.access_token,
      expiry_date: Date.now() + token.expires_in * 1000,
    };
  };
  return new Impersonated({
    sourceClient,
    targetPrincipal,
    targetScopes: scopes,
  });
};

export const firebaseAuth = (json: string) => {
  const identity = credentials.parse(JSON.parse(json));
  const {
    project_id: projectId,
    private_key: key,
    client_email: email,
  } = identity;
  if (identity.type === "x509") return { auth: federated(identity), projectId };
  if (createPrivateKey(key).asymmetricKeyType !== "rsa")
    throw new Error("Invalid key");
  return { auth: new JWT({ email, key, scopes }), projectId };
};
