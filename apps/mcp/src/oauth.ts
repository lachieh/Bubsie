import { randomBytes, randomUUID } from "node:crypto";
import { DatabaseSync } from "node:sqlite";

import { mcp } from "@better-auth/mcp";
import { oauthDeviceAuthorization } from "@better-auth/oauth-provider";
import { betterAuth } from "better-auth";
import { getMigrations } from "better-auth/db/migration";
import { jwt } from "better-auth/plugins/jwt";
import { createLocalJWKSet, jwtVerify } from "jose";

import { clientId, deviceGrant, scopes } from "./identifiers.js";

const clientScopes = [...scopes, "offline_access"];
export const accessSeconds = 15 * 60;
export const refreshSeconds = 8 * 60 * 60;

export const createVerifier = (
  issuer: string,
  resource: string,
  jwks: Parameters<typeof createLocalJWKSet>[0]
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
      payload.client_id !== clientId ||
      !payload.sub ||
      payload.aud !== resource ||
      payload.cnf
    )
      return null;
    return {
      subject: payload.sub,
      expiresAt: payload.exp,
      scopes: typeof payload.scope === "string" ? payload.scope.split(" ") : [],
    };
  };
};

export const createIssuer = async (origin: string) => {
  const database = new DatabaseSync(":memory:");
  const issuer = `${origin}/api/auth`;
  const resource = `${origin}/mcp`;
  const options = {
    baseURL: origin,
    database,
    secret: randomBytes(32).toString("hex"),
    rateLimit: { enabled: true, window: 60, max: 120 },
    plugins: [
      jwt({ jwks: { keyPairConfig: { alg: "ES256" } } }),
      oauthDeviceAuthorization({
        expiresIn: "10m",
        verificationUri: `${origin}/device`,
      }),
      mcp({
        accessTokenExpiresIn: accessSeconds,
        consentPage: "/device",
        loginPage: "/device",
        refreshTokenExpiresIn: refreshSeconds,
        refreshTokenReuseInterval: 0,
        resource,
        scopes: clientScopes,
      }),
    ],
  };
  const migrations = await getMigrations(options);
  await migrations.runMigrations();
  const auth = betterAuth(options);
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

  // The issuer and resource run together. Pin the same public JWKS we serve,
  // without trusting forwarding headers or making a loop through a proxy.
  const verify = createVerifier(issuer, resource, await auth.api.getJwks());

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
      code: record.userCode,
      id: record.id,
      scopes: record.scope.split(" "),
    };
  };

  // A distinct pairwise subject per approval prevents a second connection
  // from overwriting the first one's selected child or caregiver session.
  const decide = async (id: string, approve: boolean) => {
    const user = approve
      ? await internalAdapter.createUser(
          {
            email: `${randomUUID()}@mcp.invalid`,
            name: "Bubsie caregiver",
            emailVerified: false,
          },
          { method: "magic-link" }
        )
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
    return { subject: user?.id };
  };

  const exchange = async (path: string, params: URLSearchParams) => {
    if (params.get("client_id") !== clientId || params.has("user_id"))
      return Response.json({ error: "invalid_client" }, { status: 400 });
    if (
      params.get("resource") !== resource ||
      params.getAll("resource").length !== 1
    )
      return Response.json({ error: "invalid_target" }, { status: 400 });
    if (path === "/api/auth/device/code") {
      const requested = params.get("scope")?.split(" ") ?? [];
      if (
        !requested.includes("mcp") ||
        requested.some((s) => !clientScopes.includes(s))
      )
        return Response.json({ error: "invalid_scope" }, { status: 400 });
      await adapter.deleteMany({
        model: "deviceCode",
        where: [{ field: "expiresAt", operator: "lt", value: new Date() }],
      });
    } else if (
      ![deviceGrant, "refresh_token"].includes(params.get("grant_type") ?? "")
    ) {
      return Response.json(
        { error: "unsupported_grant_type" },
        { status: 400 }
      );
    }
    return auth.handler(
      new Request(origin + path, { method: "POST", body: params })
    );
  };

  return {
    close: () => database.close(),
    decide,
    exchange,
    pending,
    verify,
    remove: (subject: string) => internalAdapter.deleteUser(subject),
    discovery: (path: string) => auth.handler(new Request(origin + path)),
    metadata: {
      issuer,
      device_authorization_endpoint: `${issuer}/device/code`,
      token_endpoint: `${issuer}/oauth2/token`,
      jwks_uri: `${issuer}/jwks`,
      scopes_supported: clientScopes,
      grant_types_supported: [deviceGrant, "refresh_token"],
      response_types_supported: [],
      token_endpoint_auth_methods_supported: ["none"],
    },
  };
};

export type Issuer = Awaited<ReturnType<typeof createIssuer>>;
