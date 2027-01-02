import { ZPages } from "@bubsie/zpages";
import { registerZPages } from "@bubsie/zpages/hono";
import { WebStandardStreamableHTTPServerTransport } from "@modelcontextprotocol/sdk/server/webStandardStreamableHttp.js";
import { Hono } from "hono";
import { bodyLimit } from "hono/body-limit";
import { z } from "zod";

import { caregivers } from "./caregiver.js";
import type { HttpConfig } from "./config.js";
import { registerDevice } from "./device.js";
import { registerDiscovery } from "./discovery.js";
import { clientId, scopes } from "./identifiers.js";
import { createIssuer } from "./oauth.js";
import { httpTools, identity, remoteTools } from "./server.js";

const call = z.object({
  method: z.literal("tools/call"),
  params: z.object({ name: z.string() }),
});
const bearer = /^Bearer +([^\s,]+)$/iu;

export const createHttpService = async (config: HttpConfig) => {
  const { origin, allowedOrigins } = config;
  const { host } = new URL(origin);
  const resource = `${origin}/mcp`;
  const resourceMetadata = `${origin}/.well-known/oauth-protected-resource/mcp`;
  const issuer = await createIssuer(origin);
  const accounts = caregivers(config, issuer);
  const service = new Hono();
  const health = new Hono();
  registerZPages(health, new ZPages());
  service.onError((_, c) =>
    c.text(
      "Could not contact Bubsie. Confirm the server settings and try again.",
      503
    )
  );
  // Set headers on the way out. Hono drops earlier ones when a handler returns
  // its own Response.
  service.use("*", async (c, next) => {
    await next();
    if (!c.res.headers.has("Cache-Control"))
      c.header("Cache-Control", "no-store");
    c.header("X-Content-Type-Options", "nosniff");
    c.header("Vary", "Origin");
  });
  service.route("/", health);
  const app = new Hono();
  app.use("*", async (c, next) => {
    if (c.req.header("host")?.toLowerCase() !== host) return c.body(null, 403);
    await next();
  });
  registerDiscovery(app, origin);
  app.use("*", async (c, next) => {
    const source = c.req.header("origin");
    const mcp = c.req.path === "/mcp";
    if (
      source !== undefined &&
      source !== origin &&
      !(mcp && allowedOrigins.includes(source))
    )
      return c.body(null, 403);
    await next();
    c.header("Cache-Control", "no-store");
    if (source && mcp) {
      c.header("Access-Control-Allow-Origin", source);
      c.header("Access-Control-Expose-Headers", "WWW-Authenticate");
      c.header("Access-Control-Allow-Methods", "POST, OPTIONS");
      c.header(
        "Access-Control-Allow-Headers",
        "Authorization, Content-Type, MCP-Protocol-Version, MCP-Session-Id"
      );
    }
  });
  app.use(
    "*",
    bodyLimit({
      maxSize: 64 * 1024,
      onError: (c) => c.json({ error: "invalid_request" }, 413),
    })
  );
  app.route("/mcp", health);
  app.options("/mcp", (c) => c.body(null, 204));
  app.get("/.well-known/mcp/server-card.json", (c) =>
    c.json({
      ...identity,
      description:
        "Care entries and timers for one child approved by a Bubsie caregiver.",
      serverUrl: resource,
      transport: "streamable-http",
      authentication: { type: "oauth2", resourceMetadata, scopes, clientId },
      tools: remoteTools.map(({ name, description, scope }) => ({
        name,
        description,
        scope,
      })),
    })
  );
  for (const path of [
    "/.well-known/oauth-protected-resource",
    "/.well-known/oauth-protected-resource/mcp",
    "/api/auth/jwks",
  ]) {
    app.get(path, () => issuer.discovery(path));
  }
  for (const path of [
    "/.well-known/oauth-authorization-server/api/auth",
    "/api/auth/.well-known/oauth-authorization-server",
  ]) {
    app.get(path, (c) => c.json(issuer.metadata));
  }
  app.post("/api/auth/oauth2/register", async (c) => {
    if (c.req.header("content-type")?.split(";")[0] !== "application/json")
      return c.json({ error: "invalid_request" }, 415);
    return issuer.register(await c.req.json().catch(() => null));
  });
  for (const path of [
    "/api/auth/device/code",
    "/api/auth/oauth2/token",
    "/api/auth/oauth2/revoke",
  ]) {
    app.post(path, async (c) => {
      const type = c.req.header("content-type")?.split(";")[0];
      let params: URLSearchParams;
      if (type === "application/json") {
        const input = z
          .record(z.string(), z.string())
          .safeParse(await c.req.json().catch(() => null));
        if (!input.success) return c.json({ error: "invalid_request" }, 400);
        params = new URLSearchParams(input.data);
      } else if (type === "application/x-www-form-urlencoded") {
        params = new URLSearchParams(await c.req.text());
      } else return c.json({ error: "invalid_request" }, 415);
      if (params.size !== new Set(params.keys()).size)
        return c.json({ error: "invalid_request" }, 400);
      const authorization = c.req.header("authorization");
      if (path === "/api/auth/oauth2/revoke")
        return issuer.revoke(params, authorization, accounts.revoke);
      return issuer.exchange(path, params, authorization);
    });
  }
  registerDevice(app, config, accounts);

  const challenge = (
    error?: "invalid_token" | "insufficient_scope",
    write = false
  ) => {
    const required = write ? scopes : ["mcp"];
    const reason = error ? `, error="${error}"` : "";
    return Response.json(
      { error: error ?? "unauthorized" },
      {
        status: error === "insufficient_scope" ? 403 : 401,
        headers: {
          "WWW-Authenticate": `Bearer resource_metadata="${resourceMetadata}", scope="${required.join(" ")}"${reason}`,
        },
      }
    );
  };
  app.all("/mcp", async (c) => {
    const header = c.req.header("authorization");
    if (!header) return challenge();
    const token = bearer.exec(header)?.[1];
    const claims = token && (await issuer.verify(token).catch(() => null));
    if (!claims) return challenge("invalid_token");
    if (!claims.scopes.includes("mcp")) return challenge("insufficient_scope");
    if (c.req.method !== "POST")
      return c.body(null, 405, { Allow: "POST, OPTIONS" });
    const body: unknown = await c.req.json().catch(() => null);
    if (!body || Array.isArray(body))
      return c.json(
        {
          jsonrpc: "2.0",
          error: { code: -32_600, message: "Send a single JSON-RPC request." },
          id: null,
        },
        400
      );
    const tool = call.safeParse(body);
    const definition =
      tool.success &&
      remoteTools.find(({ name }) => name === tool.data.params.name);
    if (
      definition &&
      definition.scope === "mcp:write" &&
      !claims.scopes.includes("mcp:write")
    )
      return challenge("insufficient_scope", true);

    const access = await accounts.resolve(
      claims.subject,
      claims.scopes,
      claims.clientId
    );
    if (!access) return challenge("invalid_token");
    const server = httpTools(access);
    const transport = new WebStandardStreamableHTTPServerTransport({
      sessionIdGenerator: undefined,
      enableJsonResponse: true,
    });
    await server.connect(transport);
    try {
      return await transport.handleRequest(c.req.raw, {
        parsedBody: body,
        authInfo: {
          token,
          clientId: claims.clientId,
          scopes: claims.scopes,
          expiresAt: claims.expiresAt,
          resource: new URL(resource),
          extra: { userId: access.userId },
        },
      });
    } finally {
      await server.close();
    }
  });

  return {
    fetch: service.route("/", app).fetch,
    close: () => {
      accounts.close();
      issuer.close();
    },
  };
};
