import { randomBytes } from "node:crypto";
import { DatabaseSync } from "node:sqlite";

import { mcp } from "@better-auth/mcp";
import {
  getOAuthProviderApi,
  oauthDeviceAuthorization,
} from "@better-auth/oauth-provider";
import { betterAuth } from "better-auth";
import { createAuthEndpoint, isAPIError } from "better-auth/api";
import { applySetCookies, setSessionCookie } from "better-auth/cookies";
import { getMigrations } from "better-auth/db/migration";
import { jwt } from "better-auth/plugins/jwt";
import { createLocalJWKSet, jwtVerify } from "jose";
import { z } from "zod";

import {
  beginAuthorization,
  caregiverIdentity,
  clientMethods,
  clientScopes,
  denyAuthorization,
  oauthError,
  registrationRequest,
  signInSeconds,
  validScope,
} from "./browser-oauth.js";
import type { BrowserGrant } from "./browser-oauth.js";
import { clientId, deviceGrant } from "./identifiers.js";

export const accessSeconds = 15 * 60;
export const refreshSeconds = 8 * 60 * 60;
const basic = /^Basic [A-Za-z0-9+/]+=*$/iu;

const verifierPattern = /^[\w.~-]{43,128}$/u;
const validCredentials = (
  params: URLSearchParams,
  device: boolean,
  authorization?: string
) => {
  if (
    params.has("user_id") ||
    params.has("client_assertion") ||
    params.has("client_assertion_type")
  )
    return false;
  if (device)
    return (
      params.get("client_id") === clientId &&
      !authorization &&
      !params.has("client_secret")
    );
  if (authorization)
    return basic.test(authorization) && !params.has("client_secret");
  return Boolean(params.get("client_id"));
};

export const createVerifier = (
  issuer: string,
  resource: string,
  jwks: Parameters<typeof createLocalJWKSet>[0],
  registered: (id: string) => Promise<boolean> = () => Promise.resolve(false)
) => {
  const keys = createLocalJWKSet(jwks);
  return async (token: string) => {
    const { payload } = await jwtVerify(token, keys, {
      algorithms: ["ES256"],
      audience: resource,
      issuer,
      requiredClaims: ["sub", "exp", "iat", "client_id"],
      typ: "at+jwt",
    });
    if (
      typeof payload.client_id !== "string" ||
      (payload.client_id !== clientId &&
        !(await registered(payload.client_id))) ||
      !payload.sub ||
      payload.aud !== resource ||
      payload.cnf
    )
      return null;
    return {
      clientId: payload.client_id,
      subject: payload.sub,
      expiresAt: payload.exp,
      scopes: typeof payload.scope === "string" ? payload.scope.split(" ") : [],
    };
  };
};

const consentSession = (provider: ReturnType<typeof mcp>) => ({
  id: "caregiver",
  endpoints: {
    revocationTarget: createAuthEndpoint(
      {
        method: "POST",
        metadata: { SERVER_ONLY: true },
        body: z.object({
          client_id: z.string().optional(),
          client_secret: z.string().optional(),
          token: z.string().min(1),
        }),
      },
      async (ctx) => {
        const api = getOAuthProviderApi(ctx, provider.options);
        const client = await api.authenticateClient({
          requireCredentials: false,
        });
        const record = await ctx.context.adapter.findOne<{ userId: string }>({
          model: "oauthRefreshToken",
          where: [
            {
              field: "token",
              value: await api.hashToken(ctx.body.token, "refresh_token"),
            },
            { field: "clientId", value: client.clientId },
            { field: "revoked", value: null },
          ],
        });
        return ctx.json({ clientId: client.clientId, subject: record?.userId });
      }
    ),
    createCaregiverSession: createAuthEndpoint(
      { method: "POST", metadata: { SERVER_ONLY: true } },
      async (ctx) => {
        const adapter = ctx.context.internalAdapter;
        const user = await adapter.createUser(caregiverIdentity(), {
          method: "magic-link",
        });
        const session = await adapter.createSession(user.id);
        await setSessionCookie(ctx, { user, session });
        return ctx.json({ subject: user.id });
      }
    ),
  },
});

export const createIssuer = async (origin: string) => {
  const database = new DatabaseSync(":memory:");
  const issuer = `${origin}/api/auth`;
  const resource = `${origin}/mcp`;
  const provider = mcp({
    accessTokenExpiresIn: accessSeconds,
    allowDynamicClientRegistration: true,
    allowUnauthenticatedClientRegistration: true,
    clientRegistrationAllowedScopes: clientScopes,
    clientRegistrationDefaultScopes: ["mcp"],
    clientRegistrationRequirePKCE: true,
    codeExpiresIn: 90,
    consentPage: "/device",
    loginPage: "/device",
    refreshTokenExpiresIn: refreshSeconds,
    refreshTokenReuseInterval: 0,
    resource,
    scopes: clientScopes,
    signedQueryExpiresIn: signInSeconds,
  });
  const options = {
    baseURL: origin,
    database,
    secret: randomBytes(32).toString("hex"),
    rateLimit: { enabled: true, window: 60, max: 120 },
    plugins: [
      consentSession(provider),
      jwt({ jwks: { keyPairConfig: { alg: "ES256" } } }),
      oauthDeviceAuthorization({
        expiresIn: "10m",
        verificationUri: `${origin}/device`,
      }),
      provider,
    ],
  };
  const migrations = await getMigrations(options);
  await migrations.runMigrations();
  const auth = betterAuth(options);
  const oauthResponse = async (request: Request) => {
    const response = await auth.handler(request);
    if (response.status !== 429) return response;
    return Response.json(
      { error: "temporarily_unavailable" },
      {
        status: 429,
        headers: {
          "Retry-After": response.headers.get("X-Retry-After") ?? "60",
        },
      }
    );
  };
  const { adapter, internalAdapter } = await auth.$context;
  await adapter.create({
    model: "oauthClient",
    data: {
      clientId,
      name: "Bubsie MCP",
      scopes: clientScopes,
      tokenEndpointAuthMethod: "none",
      grantTypes: [deviceGrant, "refresh_token"],
      redirectUris: [],
      responseTypes: [],
      disabled: false,
    },
  });
  await adapter.create({
    model: "oauthClientResource",
    data: { clientId, resourceId: resource },
  });

  const registered = async (id: string) =>
    Boolean(
      await adapter.findOne({
        model: "oauthClient",
        where: [
          { field: "clientId", value: id },
          { field: "disabled", value: false },
        ],
      })
    );
  const verify = createVerifier(
    issuer,
    resource,
    await auth.api.getJwks(),
    registered
  );

  const revoke = async (
    params: URLSearchParams,
    authorization: string | undefined,
    disconnect: (subject: string) => Promise<void>
  ) => {
    const token = params.get("token");
    if (!token) return oauthError("invalid_request");
    if (
      !validCredentials(
        params,
        params.get("client_id") === clientId,
        authorization
      )
    )
      return oauthError("invalid_client");
    try {
      const target = await auth.api.revocationTarget({
        body: { ...Object.fromEntries(params), token },
        request: new Request(`${issuer}/oauth2/revoke`, {
          method: "POST",
          headers: authorization ? { authorization } : {},
          body: params,
        }),
        asResponse: false,
      });
      if (target.subject) await disconnect(target.subject);
      else {
        const access = await verify(token).catch(() => null);
        if (access?.clientId === target.clientId)
          await disconnect(access.subject);
      }
      return new Response(null, { status: 200 });
    } catch (error) {
      if (!isAPIError(error)) throw error;
      return Response.json({ error: "invalid_client" }, { status: 401 });
    }
  };

  const register = async (input: unknown) => {
    const request = registrationRequest(issuer, input);
    if ("status" in request) return request;
    if ((await adapter.count({ model: "oauthClient" })) >= 4096) {
      await adapter.deleteMany({
        model: "oauthClient",
        where: [
          { field: "clientId", operator: "ne", value: clientId },
          {
            field: "updatedAt",
            operator: "lt",
            value: new Date(Date.now() - 86_400_000),
          },
        ],
      });
      if ((await adapter.count({ model: "oauthClient" })) >= 4096)
        return Response.json(
          { error: "temporarily_unavailable" },
          { status: 429 }
        );
    }
    return oauthResponse(request);
  };

  const authorize = (params: URLSearchParams) =>
    beginAuthorization(auth.handler, origin, params);

  const browserDecision = async (
    pending: BrowserGrant,
    approve: boolean,
    granted: string[]
  ) => {
    if (pending.expires <= Date.now()) return null;
    if (!approve)
      return {
        redirect: denyAuthorization(pending, issuer),
        subject: undefined,
      };
    const login = await auth.api.createCaregiverSession({
      returnHeaders: true,
    });
    const { subject } = login.response;
    let accepted = false;
    try {
      const headers = new Headers({ accept: "application/json", origin });
      applySetCookies(headers, login.headers.getSetCookie());
      const consent = await auth.api.oauth2Consent({
        body: {
          oauth_query: pending.signedQuery,
          scope: granted.join(" "),
          accept: true,
        },
        headers,
      });
      const url = new URL(consent.url, origin);
      if (
        url.origin + url.pathname !== pending.redirect ||
        url.hash ||
        !url.searchParams.get("code") ||
        url.searchParams.has("error") ||
        url.searchParams.get("state") !== (pending.state ?? null) ||
        url.searchParams.get("iss") !== issuer
      )
        return null;
      await adapter.update({
        model: "oauthClient",
        where: [{ field: "clientId", value: pending.clientId }],
        update: { updatedAt: new Date() },
      });
      accepted = true;
      return { subject, redirect: url.href };
    } finally {
      if (!accepted) await internalAdapter.deleteUser(subject);
    }
  };

  const pending = async (code: string) => {
    const record = await adapter.findOne<{
      id: string;
      scope: string;
      resources: string[];
      userCode: string;
    }>({
      model: "deviceCode",
      where: [
        { field: "userCode", value: code },
        { field: "status", value: "pending" },
        { field: "oauthClientId", value: clientId },
        { field: "userId", value: null },
        { field: "expiresAt", operator: "gt", value: new Date() },
      ],
    });
    if (
      !record ||
      record.resources?.length !== 1 ||
      record.resources[0] !== resource
    )
      return null;
    return {
      kind: "device" as const,
      clientId,
      code: record.userCode,
      id: record.id,
      scopes: record.scope.split(" "),
    };
  };

  // A distinct pairwise subject per approval prevents a second connection
  // from overwriting the first one's selected child or caregiver session.
  const decide = async (id: string, approve: boolean) => {
    const user = approve
      ? await internalAdapter.createUser(caregiverIdentity(), {
          method: "magic-link",
        })
      : null;
    const changed = await adapter.updateMany({
      model: "deviceCode",
      where: [
        { field: "id", value: id },
        { field: "status", value: "pending" },
        { field: "expiresAt", operator: "gt", value: new Date() },
      ],
      update: {
        status: approve ? "approved" : "denied",
        userId: user?.id ?? null,
      },
    });
    if (!changed) {
      if (user) await internalAdapter.deleteUser(user.id);
      return null;
    }
    return { subject: user?.id, redirect: undefined };
  };

  const exchange = async (
    path: string,
    params: URLSearchParams,
    authorization?: string
  ) => {
    const grant = params.get("grant_type");
    const device =
      path === "/api/auth/device/code" ||
      grant === deviceGrant ||
      params.get("client_id") === clientId;
    if (!validCredentials(params, device, authorization))
      return oauthError("invalid_client");
    if (!device && !params.has("resource")) params.set("resource", resource);
    if (
      params.get("resource") !== resource ||
      params.getAll("resource").length !== 1
    )
      return oauthError("invalid_target");
    if (path === "/api/auth/device/code") {
      if (!validScope(params.get("scope") ?? ""))
        return oauthError("invalid_scope");
      await adapter.deleteMany({
        model: "deviceCode",
        where: [{ field: "expiresAt", operator: "lt", value: new Date() }],
      });
    } else if (
      grant !== "refresh_token" &&
      grant !== (device ? deviceGrant : "authorization_code")
    )
      return oauthError("unsupported_grant_type");
    if (
      grant === "authorization_code" &&
      (!verifierPattern.test(params.get("code_verifier") ?? "") ||
        !params.get("redirect_uri"))
    )
      return oauthError("invalid_request");
    return oauthResponse(
      new Request(origin + path, {
        method: "POST",
        body: params,
        headers: authorization ? { authorization } : {},
      })
    );
  };

  return {
    authorize,
    browserDecision,
    close: () => database.close(),
    decide,
    exchange,
    pending,
    register,
    revoke,
    verify,
    remove: (subject: string) => internalAdapter.deleteUser(subject),
    discovery: (path: string) => auth.handler(new Request(origin + path)),
    metadata: {
      issuer,
      authorization_endpoint: `${issuer}/oauth2/authorize`,
      registration_endpoint: `${issuer}/oauth2/register`,
      revocation_endpoint: `${issuer}/oauth2/revoke`,
      revocation_endpoint_auth_methods_supported: clientMethods,
      code_challenge_methods_supported: ["S256"],
      device_authorization_endpoint: `${issuer}/device/code`,
      token_endpoint: `${issuer}/oauth2/token`,
      jwks_uri: `${issuer}/jwks`,
      scopes_supported: clientScopes,
      grant_types_supported: [
        "authorization_code",
        "refresh_token",
        deviceGrant,
      ],
      response_types_supported: ["code"],
      token_endpoint_auth_methods_supported: clientMethods,
    },
  };
};

export type Issuer = Awaited<ReturnType<typeof createIssuer>>;
