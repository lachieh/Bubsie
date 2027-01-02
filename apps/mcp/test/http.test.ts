import { randomUUID } from "node:crypto";

import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StreamableHTTPClientTransport } from "@modelcontextprotocol/sdk/client/streamableHttp.js";
import {
  createLocalJWKSet,
  exportJWK,
  generateKeyPair,
  jwtVerify,
  SignJWT,
} from "jose";

import { clientId } from "../src/identifiers.js";
import { createVerifier } from "../src/oauth.js";
import { fixture, listen, result, jsonResponse } from "./fixture.js";
import type { Tokens } from "./fixture.js";

const child = randomUUID();
const caller = randomUUID();
const sibling = randomUUID();
const login = randomUUID();
let active = true;
let caregiver = true;
let online = true;
let api: Awaited<ReturnType<typeof listen>>;
let service: Awaited<ReturnType<typeof fixture>>;
let writes = 0;
let upstream: string;

describe("optional HTTP service", () => {
  beforeAll(async () => {
    upstream = await new SignJWT({})
      .setSubject(caller)
      .setExpirationTime("15m")
      .setProtectedHeader({ alg: "HS256" })
      .sign(crypto.getRandomValues(new Uint8Array(32)));
    api = await listen(async (req) => {
      if (!online) return new Response(null, { status: 503 });
      const { query, variables } = (await req.json()) as {
        query: string;
        variables: { token?: string };
      };
      let data: unknown;
      if (query.includes("verifyMcpSignIn") && variables.token === login) {
        data = {
          verifyMcpSignIn: {
            token: upstream,
            refreshToken: randomUUID(),
            user: { id: caller },
          },
        };
      } else if (query.includes("mutation Refresh")) {
        return Response.json({ errors: [{ extensions: { code: "REFUSED" } }] });
      } else if (req.headers.get("authorization") === `Bearer ${upstream}`) {
        const myBabies = active
          ? [
              { id: child, name: "<Test>", birthDate: "2026-01-01" },
              { id: sibling, name: "Sibling", birthDate: "2026-01-02" },
            ]
          : [];
        if (query.includes("logEvent")) writes += 1;
        data = {
          me: { id: caller, email: "synthetic@example.test" },
          canManageBabies: caregiver,
          myBabies,
        };
      } else return Response.json({}, { status: 401 });
      return Response.json({ data });
    });
    service = await fixture(`${api.origin}/graphql`);
  });
  afterAll(async () => {
    await service.close();
    await api.close();
  });

  const grant = async (scope: string, baby = child) => {
    const flow = await service.authorize(scope);
    const review = await flow.review(login);
    const decision = await service.post("/device/decision", {
      ticket: review.ticket,
      baby,
      decision: "allow",
    });
    if (!decision.ok) throw new Error("Consent failed");
    const response = await flow.exchange();
    if (!response.ok) throw new Error("Device exchange failed");
    return (await response.json()) as Tokens;
  };

  it("checks Host and Origin before handling discovery, CORS or authentication", async () => {
    for (const host of [
      "other.example",
      new URL(service.origin).hostname,
      "",
    ]) {
      const req = new Request(service.resource, { headers: { host } });
      await expect(service.fetch(req)).resolves.toMatchObject({ status: 403 });
    }
    for (const origin of [
      "null",
      "https://other.example",
      "http://agent.example",
    ]) {
      await expect(
        fetch(service.resource, {
          method: "OPTIONS",
          headers: { origin },
        })
      ).resolves.toMatchObject({ status: 403 });
    }
    const allowed = await fetch(service.resource, {
      method: "OPTIONS",
      headers: { origin: "https://agent.example" },
    });
    expect(allowed.status).toBe(204);
    expect(allowed.headers.get("access-control-allow-origin")).toBe(
      "https://agent.example"
    );
    const challenged = await fetch(service.resource, {
      method: "POST",
      headers: { origin: "https://agent.example" },
    });
    expect(challenged.status).toBe(401);
    expect(Object.fromEntries(challenged.headers)).toMatchObject({
      "access-control-allow-origin": "https://agent.example",
      "access-control-expose-headers": "WWW-Authenticate",
      "cache-control": "no-store",
      vary: "Origin",
      "x-content-type-options": "nosniff",
    });
    await expect(
      service.post("/device/decision", {}, "https://agent.example")
    ).resolves.toMatchObject({ status: 403 });
  });

  it("reports health to a probe that uses another Host", async () => {
    for (const path of ["/livez", "/readyz"]) {
      const res = await service.fetch(
        new Request(service.origin + path, { headers: { host: "127.0.0.1" } })
      );
      expect(res.status).toBe(200);
      await expect(res.json()).resolves.toMatchObject({
        status: "ok",
        uptime: expect.any(Number),
      });
    }
  });

  it("challenges missing, upstream and wrong-installation tokens and discovers the device endpoint", async () => {
    const missing = await service.tools();
    expect(missing.status).toBe(401);
    expect(missing.headers.get("www-authenticate")).toContain(
      `resource_metadata="${service.origin}/.well-known/oauth-protected-resource/mcp"`
    );
    for (const path of [
      "/.well-known/oauth-protected-resource",
      "/.well-known/oauth-protected-resource/mcp",
    ]) {
      const res = await fetch(service.origin + path);
      await expect(res.json()).resolves.toMatchObject({
        resource: service.resource,
        authorization_servers: [`${service.origin}/api/auth`],
        scopes_supported: ["mcp", "mcp:write"],
      });
    }
    const metadata = await fetch(
      `${service.origin}/.well-known/oauth-authorization-server/api/auth`
    );
    await expect(metadata.json()).resolves.toMatchObject({
      device_authorization_endpoint: `${service.origin}/api/auth/device/code`,
      token_endpoint: `${service.origin}/api/auth/oauth2/token`,
    });
    const other = await fixture(`${api.origin}/graphql`);
    try {
      const tokens = await grant("mcp");
      expect(tokens.refresh_token).toBeUndefined();
      for (const response of [
        await service.tools(upstream),
        await other.tools(tokens.access_token),
      ]) {
        expect(response.status).toBe(401);
        expect(response.headers.get("www-authenticate")).toContain(
          "invalid_token"
        );
      }
    } finally {
      await other.close();
    }
  });

  it("validates the issuer, exact audience, expiry and token purpose even for a trusted signer", async () => {
    const { privateKey, publicKey } = await generateKeyPair("ES256");
    const issuer = `${service.origin}/api/auth`;
    const verify = createVerifier(issuer, service.resource, {
      keys: [await exportJWK(publicKey)],
    });
    const issue = (claims: Record<string, unknown>, typ = "at+jwt") =>
      new SignJWT({
        sub: caller,
        client_id: clientId,
        iss: issuer,
        aud: service.resource,
        exp: Math.floor(Date.now() / 1000) + 60,
        scope: "mcp",
        ...claims,
      })
        .setProtectedHeader({ alg: "ES256", typ })
        .setIssuedAt()
        .sign(privateKey);
    await expect(verify(await issue({}))).resolves.toMatchObject({
      subject: caller,
      scopes: ["mcp"],
    });
    for (const invalid of [
      await issue({ iss: api.origin }),
      await issue({ aud: api.origin }),
      await issue({ exp: 1 }),
      await issue({ exp: undefined }),
      await issue({ sub: undefined }),
      await issue({}, "JWT"),
    ])
      await expect(verify(invalid)).rejects.toBeInstanceOf(Error);
    await expect(
      verify(await issue({ aud: [service.resource, api.origin] }))
    ).resolves.toBeNull();
    await expect(
      verify(await issue({ client_id: "other" }))
    ).resolves.toBeNull();
  });

  it("binds the public client, scopes and resource without caller-chosen identities", async () => {
    const request = {
      client_id: clientId,
      resource: service.resource,
      scope: "mcp",
    };
    const invalid: Record<string, string>[] = [
      { scope: "mcp:write" },
      { scope: "mcp admin" },
      { client_id: "other" },
      { resource: api.origin },
      { user_id: caller },
    ];
    for (const overrides of invalid) {
      await expect(
        service.post("/api/auth/device/code", {
          ...request,
          ...overrides,
        })
      ).resolves.toMatchObject({ status: 400 });
    }
    await expect(
      service.post("/api/auth/device/approve", {})
    ).resolves.toMatchObject({ status: 404 });
    await expect(
      service.post("/api/auth/device/token", {})
    ).resolves.toMatchObject({ status: 404 });
  });

  it("requires a caregiver and an explicit single-use decision, and honors denial", async () => {
    const flow = await service.authorize("mcp mcp:write");
    expect(flow.verification_uri).toBe(`${service.origin}/device`);
    const waiting = await service.authorize();
    await expect(jsonResponse(await waiting.exchange())).resolves.toMatchObject(
      {
        error: "authorization_pending",
      }
    );
    const { ticket, body } = await flow.review(login);
    expect(body).toContain("Log new entries");
    expect(body).toContain("&lt;Test&gt;");
    expect(body).not.toContain(upstream);
    await expect(
      service.post("/device/decision", { ticket, decision: "deny" })
    ).resolves.toMatchObject({ ok: true });
    await expect(
      service.post("/device/decision", {
        ticket,
        decision: "allow",
        baby: child,
      })
    ).resolves.toMatchObject({ status: 400 });
    await expect(jsonResponse(await flow.exchange())).resolves.toMatchObject({
      error: "access_denied",
    });
    caregiver = false;
    try {
      await expect(waiting.review(login)).rejects.toThrow("Review failed");
    } finally {
      caregiver = true;
    }
  });

  it("rejects the first write and mixed requests before dispatch and has no indirect write entry point", async () => {
    const { access_token: token } = await grant("mcp");
    const reply = await service.call(token, "log_event");
    expect(reply.status).toBe(403);
    expect(reply.headers.get("www-authenticate")).toContain(
      'scope="mcp mcp:write"'
    );
    expect(reply.headers.get("www-authenticate")).toContain(
      "insufficient_scope"
    );
    await expect(
      service.rpc(
        [
          {
            jsonrpc: "2.0",
            id: 3,
            method: "tools/call",
            params: { name: "log_event" },
          },
        ],
        token
      )
    ).resolves.toMatchObject({ status: 400 });
    for (const name of [
      "execute_code",
      "search_api",
      "get_household",
      "add_baby",
      "update_event",
      "delete_event",
    ])
      await expect(
        jsonResponse(await service.call(token, name))
      ).resolves.toMatchObject({
        result: { isError: true },
      });
    expect(writes).toBe(0);
  });

  it("connects with the SDK and serves only the tools advertised by the card", async () => {
    const { access_token: token } = await grant("mcp");
    const jwks = await jsonResponse(
      await fetch(`${service.origin}/api/auth/jwks`)
    );
    const { payload } = await jwtVerify(token, createLocalJWKSet(jwks), {
      issuer: `${service.origin}/api/auth`,
      audience: service.resource,
      requiredClaims: ["sub", "exp"],
    });
    expect(payload.scope).toBe("mcp");
    const client = new Client({ name: "test", version: "1" });
    await client.connect(
      new StreamableHTTPClientTransport(new URL(service.resource), {
        requestInit: { headers: { Authorization: `Bearer ${token}` } },
      })
    );
    try {
      const { tools } = await client.listTools();
      expect(client.getInstructions()).toContain("one child");
      for (const tool of tools) {
        const logging = tool.name === "log_event";
        expect(tool.annotations).toMatchObject({
          readOnlyHint: !logging,
          destructiveHint: logging,
          openWorldHint: false,
          idempotentHint: true,
        });
      }
      const card = await jsonResponse(
        await fetch(`${service.origin}/.well-known/mcp/server-card.json`)
      );
      expect(card.tools).toStrictEqual(
        tools.map(({ name, description, annotations }) => ({
          name,
          description,
          scope: annotations?.readOnlyHint ? "mcp" : "mcp:write",
        }))
      );
      await expect(
        client.callTool({ name: "list_babies", arguments: {} })
      ).resolves.toMatchObject({
        content: [{ text: expect.stringContaining(child) }],
      });
    } finally {
      await client.close();
    }
  });

  it("isolates approvals even for one caregiver with two children and a reused session header", async () => {
    const a = await grant("mcp");
    const b = await grant("mcp mcp:write", sibling);
    const header = { "mcp-session-id": "same-id" };
    for (const [token, id] of [
      [a.access_token, child],
      [b.access_token, sibling],
      [a.access_token, child],
    ]) {
      await expect(
        result(await service.call(token, "list_babies", {}, header))
      ).resolves.toMatchObject([{ id }]);
      await expect(
        jsonResponse(
          await service.call(token, "list_babies", { userId: caller })
        )
      ).resolves.toMatchObject({ result: { isError: true } });
    }
    const denied = await service.call(b.access_token, "log_event", {
      babyId: child,
      operationId: randomUUID(),
      type: "diaper",
      wet: true,
    });
    await expect(denied.json()).resolves.toMatchObject({
      result: { isError: true },
    });
    expect(writes).toBe(0);
    active = false;
    try {
      await expect(service.tools(a.access_token)).resolves.toMatchObject({
        status: 401,
      });
    } finally {
      active = true;
    }
    await expect(service.tools(a.access_token)).resolves.toMatchObject({
      status: 401,
    });
  });

  it("keeps a grant through an outage but clears it after a refused Bubsie session renewal", async () => {
    const first = await grant("mcp");
    online = false;
    try {
      await expect(service.tools(first.access_token)).resolves.toMatchObject({
        status: 503,
      });
    } finally {
      online = true;
    }
    await expect(service.tools(first.access_token)).resolves.toMatchObject({
      status: 200,
    });
    const original = upstream;
    try {
      upstream = await new SignJWT({})
        .setSubject(caller)
        .setExpirationTime("10s")
        .setProtectedHeader({ alg: "HS256" })
        .sign(crypto.getRandomValues(new Uint8Array(32)));
      const expiring = await grant("mcp offline_access");
      const denial = await service.tools(expiring.access_token);
      expect(denial.status).toBe(401);
      expect(denial.headers.get("www-authenticate")).toContain("invalid_token");
    } finally {
      upstream = original;
    }
  });

  it("rotates a consented refresh token without expanding read access", async () => {
    const a = await grant("mcp offline_access");
    expect(a.refresh_token).toBeTruthy();
    const form = {
      client_id: clientId,
      refresh_token: a.refresh_token ?? "",
      resource: service.resource,
      grant_type: "refresh_token",
    };
    const refreshed = await service.post("/api/auth/oauth2/token", form);
    expect(refreshed.status).toBe(200);
    const b = (await refreshed.json()) as Tokens;
    expect(b.refresh_token).not.toStrictEqual(a.refresh_token);
    await expect(
      service.call(b.access_token, "log_event")
    ).resolves.toMatchObject({ status: 403 });
    await expect(
      service.post("/api/auth/oauth2/token", form)
    ).resolves.toMatchObject({ ok: false });
  });
});
