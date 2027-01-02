import { randomUUID } from "node:crypto";

import { isNativePrivateUseRedirectUri } from "@better-auth/core/utils/redirect-uri";
import { z } from "zod";

import { scopes } from "./identifiers.js";

export const clientScopes = [...scopes, "offline_access"];
export const clientMethods = [
  "none",
  "client_secret_basic",
  "client_secret_post",
] as const;
export const signInSeconds = 15 * 60;

const loopback =
  /^http:\/\/(?:localhost|127\.0\.0\.1|\[::1\])(?::\d+)?(?:[/?]|$)/iu;
const webCallback = /^https:\/\/[^/?#@]+(?:[/?]|$)/iu;
const webHost = /^(?:[\w.-]+|\[[\da-f:]+\])$/iu;
const unsafeCharacters = /[\s\\#\p{Cc}\p{Cf}]/u;
const responseFields = [
  "code",
  "state",
  "iss",
  "error",
  "error_description",
  "error_uri",
];

const callback = z
  .string()
  .max(2048)
  .refine((value) => {
    if (unsafeCharacters.test(value) || !URL.canParse(value)) return false;
    const url = new URL(value);
    if (
      url.username ||
      url.password ||
      responseFields.some((key) => url.searchParams.has(key))
    )
      return false;
    if (url.protocol === "http:") return loopback.test(value);
    if (url.protocol === "https:")
      return webCallback.test(value) && webHost.test(url.hostname);
    return isNativePrivateUseRedirectUri(url);
  });

export const validScope = (value: string) => {
  const requested = value.split(" ");
  return (
    requested.includes("mcp") &&
    requested.every((s) => clientScopes.includes(s))
  );
};
const scope = z.string().refine(validScope);
const registration = z.object({
  redirect_uris: z.array(callback).min(1).max(12),
  grant_types: z
    .array(z.enum(["authorization_code", "refresh_token"]))
    .max(2)
    .refine((grants) => grants.includes("authorization_code"))
    .default(["authorization_code"]),
  response_types: z.tuple([z.literal("code")]).default(["code"]),
  token_endpoint_auth_method: z
    .enum(clientMethods)
    .default("client_secret_basic"),
  scope: scope.optional(),
  client_id: z.never().optional(),
  client_secret: z.never().optional(),
  skip_consent: z.never().optional(),
  require_pkce: z.never().optional(),
});
const authorization = z.object({
  client_id: z.string().min(1).max(128),
  code_challenge: z.string().regex(/^[\w-]{43}$/u),
  code_challenge_method: z.literal("S256"),
  redirect_uri: callback,
  response_type: z.literal("code"),
  scope: scope.default("mcp"),
  state: z.string().max(4096).optional(),
});

export const oauthError = (error: string) =>
  Response.json({ error }, { status: 400 });

export const registrationRequest = (issuer: string, input: unknown) => {
  const result = registration.safeParse(input);
  if (!result.success) {
    const invalidRedirect = result.error.issues.some(
      (issue) => issue.path[0] === "redirect_uris"
    );
    return oauthError(
      invalidRedirect ? "invalid_redirect_uri" : "invalid_client_metadata"
    );
  }
  return new Request(`${issuer}/oauth2/register`, {
    body: JSON.stringify({
      ...result.data,
      client_name: "MCP client",
    }),
    headers: { "Content-Type": "application/json" },
    method: "POST",
  });
};

export const beginAuthorization = async (
  handle: (request: Request) => Promise<Response>,
  origin: string,
  params: URLSearchParams
) => {
  const resource = `${origin}/mcp`;
  if (
    params.size !== new Set(params.keys()).size ||
    (params.has("resource") && params.get("resource") !== resource) ||
    params.has("request_uri") ||
    params.has("request") ||
    params.has("user_id") ||
    params.get("prompt") === "none"
  )
    return null;
  const input = authorization.safeParse(Object.fromEntries(params));
  if (!input.success) return null;
  const query = new URLSearchParams({ ...input.data, resource });
  const response = await handle(
    new Request(`${origin}/api/auth/oauth2/authorize?${query}`, {
      headers: { accept: "application/json" },
    })
  );
  if (!response.ok) return null;
  const result = z
    .object({ url: z.string(), redirect: z.literal(true) })
    .safeParse(await response.json());
  if (!result.success) return null;
  const url = new URL(result.data.url, origin);
  if (
    url.origin !== origin ||
    url.pathname !== "/device" ||
    !url.searchParams.has("sig")
  )
    return null;
  return {
    kind: "browser" as const,
    clientId: input.data.client_id,
    // Only serialize for display and navigation after exact registration matching.
    redirect: new URL(input.data.redirect_uri).href,
    scopes: input.data.scope.split(" "),
    state: input.data.state,
    signedQuery: url.search.slice(1),
    expires: Date.now() + signInSeconds * 1000,
  };
};

export type BrowserGrant = NonNullable<
  Awaited<ReturnType<typeof beginAuthorization>>
>;

export const authorizationResponse = (
  pending: BrowserGrant,
  issuer: string,
  code?: string
) => {
  const params = new URLSearchParams(
    code ? { code } : { error: "access_denied" }
  );
  if (pending.state !== undefined) params.set("state", pending.state);
  params.set("iss", issuer);
  const separator = pending.redirect.includes("?") ? "&" : "?";
  return `${pending.redirect}${separator}${params}`;
};

export const approvedRedirect = (
  pending: BrowserGrant,
  issuer: string,
  result: string
) => {
  const url = new URL(result, issuer);
  const code = url.searchParams.get("code");
  if (!code) return null;
  const redirect = authorizationResponse(pending, issuer, code);
  // Compare the provider's serialized response, then retain the client's original query encoding.
  const expected = new URL(redirect);
  expected.search = expected.searchParams.toString();
  return url.href === expected.href ? redirect : null;
};

export const caregiverIdentity = () => ({
  email: `${randomUUID()}@mcp.invalid`,
  name: "Bubsie caregiver",
  emailVerified: false,
});
